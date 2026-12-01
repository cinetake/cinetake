// SPDX-License-Identifier: GPL-3.0-or-later
// Cinetake private one-request speech worker.
// VAD validation/sample mapping derived from the pinned OpenScreen MIT helper;
// its notice is retained separately. This candidate recognizes merged VAD islands
// with fixed original-PCM context. Separate token observation; no word grouping.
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
constexpr uint32_t RATE = 16000, THREADS = 4, MAX_FRAMES = 20 * RATE;
constexpr uint32_t MAX_SEGMENTS = 4096, MAX_TEXT = 1024 * 1024, MAX_ONE_TEXT = 65536;
constexpr uint32_t MAX_VAD_SPANS = 512;
constexpr uint32_t MAX_TOKENS = 1024, MAX_NATIVE_TOKENS = 8192;
constexpr int64_t ISLAND_CONTEXT = 8000; // Fixed 500 ms per edge, before any measurement.
constexpr char MODEL_SHA[] = "317eb69c11673c9de1e1f0d459b253999804ec71ac4c23c17ecf5fbe24e259a1";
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
struct Island { int64_t from, end; };

std::vector<Island> vad_islands(whisper_vad_segments* spans, uint32_t n) {
    const int count = whisper_vad_segments_n_segments(spans);
    require(count >= 0 && count <= static_cast<int>(MAX_VAD_SPANS), "vad_span_limit");
    const auto to_sample = [n](float cs) -> int64_t {
        require(std::isfinite(cs), "invalid_vad_time");
        const double value = static_cast<double>(cs) * 160.0;
        require(value >= -16000 && value <= static_cast<double>(n) + 16000, "invalid_vad_time");
        return std::clamp<int64_t>(std::llround(value), 0, n);
    };
    // Validate every default-Silero span with the unchanged D094 admission
    // before deriving any islands or invoking ASR. No invalid span is skipped.
    std::vector<Island> validated;
    int64_t previous_end = 0;
    for (int i = 0; i < count; ++i) {
        const int64_t from = to_sample(whisper_vad_segments_get_segment_t0(spans, i));
        const int64_t end = to_sample(whisper_vad_segments_get_segment_t1(spans, i));
        require(end > from && from >= previous_end, "invalid_vad_order");
        const int64_t next = i + 1 < count ? to_sample(whisper_vad_segments_get_segment_t0(spans, i + 1)) : n;
        require(next >= end, "invalid_vad_order");
        validated.push_back({from, end});
        previous_end = end;
    }
    std::vector<Island> islands;
    for (const auto& span : validated) {
        const Island expanded{std::max<int64_t>(0, span.from - ISLAND_CONTEXT),
                              std::min<int64_t>(n, span.end + ISLAND_CONTEXT)};
        if (!islands.empty() && expanded.from <= islands.back().end) {
            islands.back().end = std::max(islands.back().end, expanded.end);
        } else {
            islands.push_back(expanded);
        }
    }
    // The union consumes each actual source sample at most once. Touching
    // expanded spans have already merged; no zeros or gap concatenation exist.
    require(islands.size() <= MAX_VAD_SPANS, "vad_work_limit");
    int64_t total = 0;
    previous_end = -1;
    for (const auto& island : islands) {
        require(island.from >= 0 && island.end > island.from && island.end <= n
                && island.from > previous_end, "invalid_vad_island");
        const int64_t len = island.end - island.from;
        require(len <= static_cast<int64_t>(n) - total, "vad_work_limit");
        total += len;
        previous_end = island.end;
    }
    return islands;
}

int64_t relative_sample(int64_t centiseconds, int64_t island_length) {
    require(centiseconds >= 0 && centiseconds <= std::numeric_limits<int64_t>::max() / 160,
            "invalid_native_time");
    const int64_t sample = centiseconds * 160;
    // Check the raw native domain before adding the original source offset.
    // No clamping, guessed endpoints or mapping into a neighbouring island.
    require(sample <= island_length, "native_time_outside_input");
    return sample;
}

void copy_segments(whisper_context* ctx, const Island& island, Bytes& body,
                   uint32_t& segment_total, size_t& text_total, Bytes& tokens,
                   uint32_t& token_total, uint32_t& native_total, size_t& token_text_total) {
    const int count = whisper_full_n_segments(ctx);
    require(count >= 0 && static_cast<uint32_t>(count) <= MAX_SEGMENTS - segment_total, "segment_limit");
    for (int i = 0; i < count; ++i) {
        const int64_t from = relative_sample(whisper_full_get_segment_t0(ctx, i), island.end - island.from);
        const int64_t end = relative_sample(whisper_full_get_segment_t1(ctx, i), island.end - island.from);
        require(end > from, "invalid_native_interval");
        require(island.from <= std::numeric_limits<int64_t>::max() - end, "invalid_native_time");
        const char* text = whisper_full_get_segment_text(ctx, i);
        require(text != nullptr, "missing_segment_text");
        size_t len = 0;
        while (len <= MAX_ONE_TEXT && text[len] != '\0') ++len;
        require(len <= MAX_ONE_TEXT && len <= MAX_TEXT - text_total, "segment_text_limit");
        // Copy all checked bytes now: the next whisper_full clears ctx results.
        i64(body, island.from + from);
        i64(body, island.from + end);
        u32(body, static_cast<uint32_t>(len));
        body.insert(body.end(), text, text + len);
        text_total += len;
        const int token_count = whisper_full_n_tokens(ctx, i);
        require(token_count >= 0 && static_cast<uint32_t>(token_count) <= MAX_NATIVE_TOKENS - native_total,
                "native_token_limit");
        native_total += static_cast<uint32_t>(token_count);
        const int vocabulary = whisper_n_vocab(ctx);
        for (int token = 0; token < token_count; ++token) {
            const int id = whisper_full_get_token_id(ctx, i, token);
            require(id >= 0 && id < vocabulary, "invalid_token_id");
            if (id >= whisper_token_eot(ctx)) continue; // DTW does not compute these fields.
            require(token_total < MAX_TOKENS, "text_token_limit");
            const char* bytes = whisper_full_get_token_text(ctx, i, token);
            require(bytes != nullptr, "missing_token_text");
            size_t bytes_len = 0;
            while (bytes_len <= MAX_ONE_TEXT && bytes[bytes_len] != '\0') ++bytes_len;
            require(bytes_len <= MAX_ONE_TEXT && bytes_len <= MAX_TEXT - token_text_total,
                    "token_text_limit");
            // Samplers initialize t_dtw=-1. DTW writes text tokens only, after
            // segment creation. Never inspect the inactive heuristic t0/t1.
            const auto data = whisper_full_get_token_data(ctx, i, token);
            const int64_t point = data.t_dtw;
            require(point == -1 || (point >= 0 && point <= std::numeric_limits<int64_t>::max() / 160),
                    "invalid_token_time");
            require(point == -1 || point * 160 < island.end - island.from, "token_time_outside_input");
            u32(tokens, segment_total + static_cast<uint32_t>(i));
            i64(tokens, island.from); i64(tokens, island.end);
            u32(tokens, static_cast<uint32_t>(id)); i64(tokens, point);
            u32(tokens, static_cast<uint32_t>(bytes_len));
            tokens.insert(tokens.end(), bytes, bytes + bytes_len);
            ++token_total; token_text_total += bytes_len;
        }
    }
    segment_total += static_cast<uint32_t>(count);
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
    cp.use_gpu = false; cp.flash_attn = false; cp.dtw_token_timestamps = true;
    cp.dtw_aheads_preset = WHISPER_AHEADS_LARGE_V3_TURBO;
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
    const auto islands = vad_islands(spans.get(), n);
    auto params = whisper_full_default_params(WHISPER_SAMPLING_GREEDY);
    params.n_threads = THREADS; params.language = args[8].c_str();
    params.translate = false; params.detect_language = false;
    params.token_timestamps = false; params.vad = false;
    params.print_progress = false; params.print_realtime = false; params.print_timestamps = false; params.print_special = false;
    // The pinned native default is true; never carry a previous island's text
    // into the next island as a decoder prompt. Other native defaults stay exact.
    require(params.no_context, "invalid_job_options");
    Bytes body, tokens;
    uint32_t segment_total = 0, token_total = 0, native_total = 0;
    size_t text_total = 0, token_text_total = 0;
    for (const auto& island : islands) {
        require(whisper_full(ctx.get(), params, pcm.data() + static_cast<size_t>(island.from),
                             static_cast<int>(island.end - island.from)) == 0, "recognition_failed");
        copy_segments(ctx.get(), island, body, segment_total, text_total,
                      tokens, token_total, native_total, token_text_total);
    }
    // Zero VAD means zero ASR calls. No successful response or partial segment
    // frame is published until every nonempty island and aggregate cap passes.
    Bytes result; append(result, "CTP4WRD1"); result.insert(result.end(), nonce.begin(), nonce.end());
    u32(result, segment_total);
    result.insert(result.end(), body.begin(), body.end());
    u32(result, token_total);
    result.insert(result.end(), tokens.begin(), tokens.end());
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
