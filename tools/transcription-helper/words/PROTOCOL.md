# CTP4WRD1 private result

All integers are little-endian. Outer frames remain u32 kind, u32 body length.
Exactly one ready frame1, one request3 with EOF, one successful result2 with EOF;
bounded error4 instead of result is failure. Parent also requires natural exit0,
stderr EOF and actual owned process/I/O retirement. Readiness body is unchanged
CTP4RDY1+nonce16+build32+model32+VAD32+u32(16000,4,1)+language2, but the build is
this helper's distinct canonical identity. Request remains CTP4REQ1+nonce16+
u32 frame count+PCM16; frame count1..320000. No other profile may accept its result.

Result body, in exact order:

1. Eight ASCII bytes CTP4WRD1, nonce16, u32 segment count (max4096).
2. Each segment: i64 request-relative start sample, i64 end sample, u32 UTF8 byte
   length, literal original segment bytes. Existing interval/text guards remain.
3. u32 text-token count (max1024).
4. Each text token: u32 global segment index, i64 island start sample, i64 island
   end sample, u32 native token ID, i64 raw t_dtw centiseconds, u32 byte length,
   literal public C-string bytes. Indices follow native segment/token order.

Only id<eot text tokens are emitted. Vocabulary validity is checked natively.
These fragments may split UTF8; reconstruct the entire segment before decoding
or finding byte spans. No token is independently a word. Empty fragments remain
literal. Each byte string<=65536; aggregate segment bytes<=1MiB and aggregate
token bytes<=1MiB separately. Result body max2215968 bytes. Native traversal also
refuses more than8192 total tokens including non-text tokens, before iteration.

The initialized -1 DTW sentinel is emitted unchanged. Any other negative,
overflowing or nonnegative point outside its half-open island refuses all output.
Only the DTW member for text tokens is read; heuristic t0/t1 are not read.
Request-relative point = island start + raw centiseconds*160. Original source
origin and retained crop offset are added only by the app's checked model clocks.
No segment endpoint containment or monotone point order is inferred from DTW.

Rust must require token concatenation exactly equals each segment's original
UTF8 bytes. Words are maximal non-whitespace chunks trimmed to first/last Unicode
alphanumeric at their edges. Keep inner punctuation. Pick the first overlapping
native text token; one token overlapping multiple word spans refuses. Missing or
unavailable selected points, support mismatch and more than512 words refuse the
whole analysis. No interpolation, end times, cuts or reviewed-text retiming.
No recognized words means no saved word-point data, never Some(empty).
