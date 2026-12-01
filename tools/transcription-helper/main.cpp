// SPDX-License-Identifier: GPL-3.0-or-later
// Cinetake private one-request speech worker.
// VAD concatenation/map semantics derived from the pinned OpenScreen MIT helper;
// its notice is retained separately. No HTTP, word heuristics or DTW code.
#include "whisper.h"
#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <iostream>
#include <limits>
#include <memory>
#include <stdexcept>
#include <string>
#include <vector>
#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#include <windows.h>
#include <shellapi.h>
#endif

namespace {
constexpr uint32_t RATE = 16000, THREADS = 4, MAX_FRAMES = 60 * RATE;
constexpr uint32_t MAX_SEGMENTS = 4096, MAX_TEXT = 1024 * 1024, MAX_ONE_TEXT = 65536;
constexpr uint32_t MAX_VAD_SPANS = 512;
constexpr char MODEL_SHA[] = "49c8fb02b65e6049d5fa6c04f81f53b867b5ec9540406812c643f177317f779f";
constexpr char VAD_SHA[] = "2aa269b785eeb53a82983a20501ddf7c1d9c48e33ab63a41391ac6c9f7fb6987";
using Bytes = std::vector<uint8_t>;

void require(bool condition, const char* code) {
    if (!condition) throw std::runtime_error(code);
}
void u32(Bytes& out, uint32_t value) {
    for (unsigned i = 0; i < 4; ++i) out.push_back(static_cast<uint8_t>(value >> (8 * i)));
}
void i64(Bytes& out, int64_t value) {
    const auto bits = static_cast<uint64_t>(value);
    for (unsigned i = 0; i < 8; ++i) out.push_back(static_cast<uint8_t>(bits >> (8 * i)));
}
void append(Bytes& out, const std::string& text) { out.insert(out.end(), text.begin(), text.end()); }
void raw_read(void* dst, size_t size) {
    std::cin.read(static_cast<char*>(dst), static_cast<std::streamsize>(size));
    require(static_cast<size_t>(std::cin.gcount()) == size, "truncated_request");
}
uint32_t read_u32() {
    std::array<uint8_t, 4> b{}; raw_read(b.data(), b.size());
    return uint32_t(b[0]) | uint32_t(b[1]) << 8 | uint32_t(b[2]) << 16 | uint32_t(b[3]) << 24;
}
Bytes hex(const std::string& text) {
    require(text.size() % 2 == 0, "bad_hex");
    Bytes result;
    for (size_t i = 0; i < text.size(); i += 2) {
        auto digit = [](char c) -> uint8_t {
            if (c >= '0' && c <= '9') return static_cast<uint8_t>(c - '0');
            if (c >= 'a' && c <= 'f') return static_cast<uint8_t>(c - 'a' + 10);
            throw std::runtime_error("bad_hex");
        };
        result.push_back(static_cast<uint8_t>(digit(text[i]) * 16 + digit(text[i + 1])));
    }
    return result;
}
void frame(uint32_t kind, const Bytes& body) {
    Bytes head; u32(head, kind); u32(head, static_cast<uint32_t>(body.size()));
    std::cout.write(reinterpret_cast<const char*>(head.data()), static_cast<std::streamsize>(head.size()));
    std::cout.write(reinterpret_cast<const char*>(body.data()), static_cast<std::streamsize>(body.size()));
    std::cout.flush();
    require(bool(std::cout), "stdout_failed");
}
std::vector<std::string> args_utf8(int argc, char** argv) {
#ifdef _WIN32
    int count = 0;
    wchar_t** wide = CommandLineToArgvW(GetCommandLineW(), &count);
    require(wide != nullptr, "arguments_failed");
    struct Free { wchar_t** p; ~Free() { LocalFree(p); } } cleanup{wide};
    std::vector<std::string> result;
    for (int i = 0; i < count; ++i) {
        const int size = WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, wide[i], -1, nullptr, 0, nullptr, nullptr);
        require(size > 0, "invalid_argument_encoding");
        std::string text(static_cast<size_t>(size), '\0');
        require(WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, wide[i], -1, text.data(), size, nullptr, nullptr) == size,
                "invalid_argument_encoding");
        text.pop_back(); result.push_back(std::move(text));
    }
    (void)argc; (void)argv;
    return result;
#else
    return {argv, argv + argc};
#endif
}
struct Kept { int64_t at, from, len; };

// Retain the original gap-to-nearest-kept-edge mapping in integer samples.
// First reject native times outside the actual concatenated buffer: do not
// conceal them with the original helper's first/last edge saturation.
int64_t original_sample(int64_t centiseconds, const std::vector<Kept>& kept, size_t speech_size) {
    require(centiseconds >= 0 && centiseconds <= std::numeric_limits<int64_t>::max() / 160,
            "invalid_native_time");
    const int64_t x = centiseconds * 160;
    require(x <= static_cast<int64_t>(speech_size) && !kept.empty(), "native_time_outside_input");
    for (size_t i = 0; i < kept.size(); ++i) {
        const auto& k = kept[i];
        if (x < k.at) {
            if (i == 0) return k.from;
            const auto& p = kept[i - 1];
            return x - (p.at + p.len) <= k.at - x ? p.from + p.len : k.from;
        }
        if (x < k.at + k.len) return k.from + x - k.at;
    }
    return kept.back().from + kept.back().len;
}
void quiet_log(ggml_log_level, const char*, void*) {}

int run(int argc, char** argv) {
#ifdef _WIN32
    require(_setmode(_fileno(stdin), _O_BINARY) != -1 && _setmode(_fileno(stdout), _O_BINARY) != -1,
            "binary_pipe_failed");
#endif
    const auto args = args_utf8(argc, argv);
    require(args.size() == 9 && args[1] == "--model" && args[3] == "--vad" && args[5] == "--nonce"
            && args[7] == "--language", "invalid_arguments");
    const auto nonce = hex(args[6]);
    require(nonce.size() == 16 && (args[8] == "de" || args[8] == "en"), "invalid_job_options");
    const auto build = hex(CT_SPEECH_BUILD_ID);
    require(build.size() == 32, "invalid_build_identity");
    whisper_log_set(quiet_log, nullptr);
    ggml_log_set(quiet_log, nullptr);

    auto cp = whisper_context_default_params();
    cp.use_gpu = false; cp.flash_attn = false; cp.dtw_token_timestamps = false;
    std::unique_ptr<whisper_context, decltype(&whisper_free)> ctx(
        whisper_init_from_file_with_params(args[2].c_str(), cp), whisper_free);
    require(bool(ctx), "model_load_failed");
    auto vp = whisper_vad_default_context_params(); vp.n_threads = THREADS; vp.use_gpu = false;
    std::unique_ptr<whisper_vad_context, decltype(&whisper_vad_free)> vad(
        whisper_vad_init_from_file_with_params(args[4].c_str(), vp), whisper_vad_free);
    require(bool(vad), "vad_load_failed");

    Bytes ready; append(ready, "CTP4RDY1");
    ready.insert(ready.end(), nonce.begin(), nonce.end());
    ready.insert(ready.end(), build.begin(), build.end());
    for (const auto* hash : {MODEL_SHA, VAD_SHA}) { const auto b = hex(hash); ready.insert(ready.end(), b.begin(), b.end()); }
    u32(ready, RATE); u32(ready, THREADS); u32(ready, 1); append(ready, args[8]);
    frame(1, ready);

    require(read_u32() == 3, "request_kind");
    const uint32_t size = read_u32();
    require(size >= 30 && size <= 28 + MAX_FRAMES * 2, "request_size");
    std::array<uint8_t, 24> header{}; raw_read(header.data(), header.size());
    require(std::memcmp(header.data(), "CTP4REQ1", 8) == 0
            && std::equal(nonce.begin(), nonce.end(), header.begin() + 8), "request_identity");
    const uint32_t n = read_u32();
    require(n > 0 && n <= MAX_FRAMES && size == 28 + n * 2, "request_frame_count");
    std::vector<float> pcm(n);
    for (uint32_t i = 0; i < n; ++i) {
        std::array<uint8_t, 2> b{}; raw_read(b.data(), b.size());
        const uint32_t raw = uint32_t(b[0]) | uint32_t(b[1]) << 8;
        const int32_t signed_value = raw < 32768 ? static_cast<int32_t>(raw) : static_cast<int32_t>(raw) - 65536;
        pcm[i] = static_cast<float>(signed_value) / 32768.0f;
    }
    require(std::cin.get() == std::char_traits<char>::eof() && !std::cin.bad(), "trailing_request_bytes");

    std::unique_ptr<whisper_vad_segments, decltype(&whisper_vad_free_segments)> spans(
        whisper_vad_segments_from_samples(vad.get(), whisper_vad_default_params(), pcm.data(), static_cast<int>(n)),
        whisper_vad_free_segments);
    require(bool(spans), "vad_failed");
    const int count = whisper_vad_segments_n_segments(spans.get());
    require(count >= 0 && count <= static_cast<int>(MAX_VAD_SPANS), "vad_span_limit");
    const auto to_sample = [n](float cs) -> int64_t {
        require(std::isfinite(cs), "invalid_vad_time");
        const double value = static_cast<double>(cs) * 160.0;
        require(value >= -16000 && value <= static_cast<double>(n) + 16000, "invalid_vad_time");
        return std::clamp<int64_t>(std::llround(value), 0, n);
    };
    std::vector<Kept> kept;
    std::vector<float> speech;
    int64_t previous_end = 0;
    for (int i = 0; i < count; ++i) {
        const int64_t from = to_sample(whisper_vad_segments_get_segment_t0(spans.get(), i));
        const int64_t end = to_sample(whisper_vad_segments_get_segment_t1(spans.get(), i));
        require(end > from && from >= previous_end, "invalid_vad_order");
        const int64_t next = i + 1 < count ? to_sample(whisper_vad_segments_get_segment_t0(spans.get(), i + 1)) : n;
        require(next >= end, "invalid_vad_order");
        const int64_t to = std::max(end, std::min(end + 1600, next));
        if (!kept.empty()) speech.insert(speech.end(), 1600, 0.0f);
        kept.push_back({static_cast<int64_t>(speech.size()), from, to - from});
        speech.insert(speech.end(), pcm.begin() + from, pcm.begin() + to);
        previous_end = end;
    }
    require(speech.size() <= MAX_FRAMES + MAX_VAD_SPANS * 1600, "vad_work_limit");
    auto params = whisper_full_default_params(WHISPER_SAMPLING_GREEDY);
    params.n_threads = THREADS; params.language = args[8].c_str();
    params.translate = false; params.detect_language = false;
    params.token_timestamps = false; params.vad = false;
    params.print_progress = false; params.print_realtime = false; params.print_timestamps = false; params.print_special = false;
    if (!speech.empty()) require(whisper_full(ctx.get(), params, speech.data(), static_cast<int>(speech.size())) == 0,
                                 "recognition_failed");
    const int segments = speech.empty() ? 0 : whisper_full_n_segments(ctx.get());
    require(segments >= 0 && segments <= static_cast<int>(MAX_SEGMENTS), "segment_limit");
    Bytes result; append(result, "CTP4RES1"); result.insert(result.end(), nonce.begin(), nonce.end());
    u32(result, static_cast<uint32_t>(segments));
    size_t text_total = 0;
    for (int i = 0; i < segments; ++i) {
        const char* text = whisper_full_get_segment_text(ctx.get(), i);
        require(text != nullptr, "missing_segment_text");
        size_t len = 0;
        while (len <= MAX_ONE_TEXT && text[len] != '\0') ++len;
        require(len <= MAX_ONE_TEXT && text_total + len <= MAX_TEXT, "segment_text_limit");
        text_total += len;
        i64(result, original_sample(whisper_full_get_segment_t0(ctx.get(), i), kept, speech.size()));
        i64(result, original_sample(whisper_full_get_segment_t1(ctx.get(), i), kept, speech.size()));
        u32(result, static_cast<uint32_t>(len));
        result.insert(result.end(), text, text + len);
    }
    frame(2, result);
    return 0;
}
} // namespace

int main(int argc, char** argv) {
    try { return run(argc, argv); }
    catch (const std::exception& error) {
        // Only our bounded diagnostic codes are serialized; no audio/text/logs.
        try {
            const std::string message(error.what());
            Bytes body; append(body, message.size() <= 512 ? message : "native_failure"); frame(4, body);
        } catch (...) {}
        return 2;
    } catch (...) { return 3; }
}
