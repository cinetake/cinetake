// Read-only Restart Manager snapshot for one explicitly owned log file.
// No shutdown, restart, process termination, or handle-closing API is exposed.
using System;
using System.Runtime.InteropServices;
using System.Text;

namespace CtTools.NativeHistoryAcceptance
{
    public static class FileLock
    {
        [StructLayout(LayoutKind.Sequential)]
        private struct UniqueProcess
        {
            public uint Id;
            public System.Runtime.InteropServices.ComTypes.FILETIME Started;
        }
        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        private struct ProcessInfo
        {
            public UniqueProcess Process;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 256)] public string Name;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 64)] public string Service;
            public uint Type, Status, Session;
            [MarshalAs(UnmanagedType.Bool)] public bool Restartable;
        }
        [DllImport("rstrtmgr.dll", CharSet = CharSet.Unicode)]
        private static extern int RmStartSession(out uint session, uint flags, StringBuilder key);
        [DllImport("rstrtmgr.dll", CharSet = CharSet.Unicode)]
        private static extern int RmRegisterResources(uint session, uint files,
            [MarshalAs(UnmanagedType.LPArray, ArraySubType = UnmanagedType.LPWStr)] string[] names,
            uint applications, IntPtr processes, uint services, IntPtr serviceNames);
        [DllImport("rstrtmgr.dll", CharSet = CharSet.Unicode)]
        private static extern int RmGetList(uint session, out uint needed, ref uint count,
            [In, Out] ProcessInfo[] entries, ref uint reasons);
        [DllImport("rstrtmgr.dll")]
        private static extern int RmEndSession(uint session);

        private static string Scalar(string value)
        {
            StringBuilder text = new StringBuilder();
            foreach (char c in value ?? "")
            {
                if (text.Length == 160) break;
                text.Append(Char.IsControl(c) ? ' ' : c);
            }
            return text.ToString();
        }
        public static string Query(string path)
        {
            uint session;
            int result = RmStartSession(out session, 0, new StringBuilder(33));
            if (result != 0) return "RestartManager start error=" + result;
            try
            {
                result = RmRegisterResources(session, 1, new string[] { path }, 0, IntPtr.Zero, 0, IntPtr.Zero);
                if (result != 0) return "RestartManager registration error=" + result;
                uint needed, count = 32, reasons = 0;
                ProcessInfo[] entries = new ProcessInfo[count];
                result = RmGetList(session, out needed, ref count, entries, ref reasons);
                if (result != 0) return "RestartManager list error=" + result + " needed=" + needed;
                if (count > entries.Length) return "RestartManager invalid count";
                StringBuilder text = new StringBuilder("RestartManager count=" + count);
                for (int i = 0; i < count; i++)
                {
                    ProcessInfo entry = entries[i];
                    ulong start = ((ulong)(uint)entry.Process.Started.dwHighDateTime << 32)
                        | (uint)entry.Process.Started.dwLowDateTime;
                    text.Append("; pid=" + entry.Process.Id + " startFileTime=" + start
                        + " name='" + Scalar(entry.Name) + "' service='" + Scalar(entry.Service) + "'");
                }
                return text.ToString();
            }
            finally { RmEndSession(session); }
        }
    }
}
