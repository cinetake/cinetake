// Synthetic libtest-shaped output only. No Win32, capture, audio or input calls.
using System;
using System.IO;
using System.Reflection;

internal static class FaultChild
{
    private const string Marker = "PASS: four owned 320x240 patterns; exact RGBA and raw/decoded 4-fps PTS; output removed";

    private static int Main(string[] arguments)
    {
        string mode = Path.GetFileNameWithoutExtension(Assembly.GetExecutingAssembly().Location);
        if (!mode.StartsWith("probe-", StringComparison.Ordinal)) return 98;
        mode = mode.Substring(6);
        bool occluded = mode.StartsWith("occluded-", StringComparison.Ordinal);
        string test = occluded ? "captures_owned_window_through_owned_occluder" : "captures_only_the_owned_generated_window";
        string[] expected = { "--ignored", "--exact", test, "--nocapture", "--test-threads=1" };
        if (arguments.Length != expected.Length) return 98;
        for (int index = 0; index < expected.Length; index++)
            if (arguments[index] != expected[index]) return 98;
        if (Environment.GetEnvironmentVariable("CT_OWNED_WINDOW_CAPTURE") != "1") return 98;
        string media = Environment.GetEnvironmentVariable("CT_OWNED_WINDOW_OUTPUT_DIR");
        if (String.IsNullOrEmpty(media) || !Directory.Exists(media)) return 98;
        if (Environment.GetEnvironmentVariable("CT_OWNED_WINDOW_OCCLUDED") != (occluded ? "1" : null)) return 98;
        Console.WriteLine("CONTROL mode=" + mode);
        if (occluded) mode = mode.Substring("occluded-".Length);
        string marker = occluded ? "PASS: four owned 320x240 patterns while fully covered; exact RGBA and raw/decoded 4-fps PTS; output removed" : Marker;

        if (mode == "leftover")
            File.WriteAllText(Path.Combine(media, "left-by-control.txt"), "owned synthetic control");
        if (mode == "wrong") Console.WriteLine("PASS: deliberately incorrect synthetic marker");
        else if (mode == "original-marker") Console.WriteLine(Marker);
        else if (mode != "missing") Console.WriteLine(marker);
        if (mode == "duplicate") Console.WriteLine(marker);
        int passed = mode == "zero-tests" ? 0 : 1;
        Console.WriteLine("test result: ok. " + passed + " passed; 0 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.00s");
        if (mode == "nonzero") return 7;
        return mode == "positive" || mode == "missing" || mode == "wrong"
            || mode == "duplicate" || mode == "leftover" || mode == "zero-tests" || mode == "original-marker" ? 0 : 98;
    }
}
