// A real, owned native-command process for the packager's version probe.
// C# 5 syntax keeps the fixture compilable by the installed .NET Framework SDK.
using System;
using System.IO;
using System.Threading;

internal static class VersionFixture
{
    private static int Main(string[] args)
    {
        string directory = AppDomain.CurrentDomain.BaseDirectory;
        string mode = File.ReadAllText(Path.Combine(directory, "mode.txt")).Trim();
        if (args.Length != 2 || args[0] != "-hide_banner" || args[1] != "-version")
        {
            Console.Error.WriteLine("Unexpected version-probe arguments.");
            return 64;
        }
        File.WriteAllText(Path.Combine(directory, "started.txt"), mode + ":-hide_banner|-version");
        try
        {
            if (mode != "no-output")
            {
                Console.WriteLine("ffmpeg version package-version-fixture");
                Console.Out.Flush();
                // Deliberately keep the producer alive after the first line. The
                // bounded tail also exceeds normal redirected pipe capacities.
                Thread.Sleep(250);
                string tail = "fixture-tail-" + new string('x', 4096);
                for (int i = 0; i < 512; i++)
                    Console.WriteLine(tail);
                Console.Out.Flush();
            }
            int result = mode == "late-error" ? 7 : 0;
            if (mode != "success" && mode != "late-error" && mode != "no-output")
                throw new InvalidOperationException("Unknown private fixture mode.");
            // Never write this marker from finally or after a failed stdout write.
            File.WriteAllText(Path.Combine(directory, "completed.txt"), mode + ":" + result);
            return result;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine(error.GetType().Name + ": " + error.Message);
            return 79;
        }
    }
}
