// Windows-only ownership boundary for package acceptance and its timeout control.
// Every child starts suspended, enters a kill-on-close job, then resumes. No child
// can run outside that boundary. Only the three explicit standard handles inherit.
using System;
using System.Collections;
using System.Collections.Generic;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Text;

namespace CtTools.PackageAcceptance
{
    public sealed class OwnedProcess : IDisposable
    {
        private IntPtr job, process, output, error;
        public uint Id { get; private set; }

        [StructLayout(LayoutKind.Sequential)] private struct SecurityAttributes
        { public int Size; public IntPtr Descriptor; [MarshalAs(UnmanagedType.Bool)] public bool Inherit; }
        [StructLayout(LayoutKind.Sequential)] private struct BasicLimit
        {
            public long ProcessTime, JobTime;
            public uint Flags;
            public UIntPtr MinWorkingSet, MaxWorkingSet;
            public uint ActiveLimit;
            public UIntPtr Affinity;
            public uint Priority, Scheduling;
        }
        [StructLayout(LayoutKind.Sequential)] private struct IoCounters
        { public ulong ReadOps, WriteOps, OtherOps, ReadBytes, WriteBytes, OtherBytes; }
        [StructLayout(LayoutKind.Sequential)] private struct ExtendedLimit
        {
            public BasicLimit Basic;
            public IoCounters Io;
            public UIntPtr ProcessMemory, JobMemory, PeakProcessMemory, PeakJobMemory;
        }
        [StructLayout(LayoutKind.Sequential)] private struct Accounting
        {
            public long User, Kernel, UserPeriod, KernelPeriod;
            public uint PageFaults, Total, Active, Terminated;
        }
        [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] private struct StartupInfo
        {
            public int Size;
            public IntPtr Reserved, Desktop, Title;
            public uint X, Y, Width, Height, CharsX, CharsY, Fill, Flags;
            public ushort Show, ReservedBytes;
            public IntPtr ReservedBuffer, Input, Output, Error;
        }
        [StructLayout(LayoutKind.Sequential)] private struct StartupInfoEx
        { public StartupInfo Basic; public IntPtr Attributes; }
        [StructLayout(LayoutKind.Sequential)] private struct ProcessInformation
        { public IntPtr Process, Thread; public uint ProcessId, ThreadId; }

        [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
        private static extern IntPtr CreateJobObjectW(IntPtr attributes, string name);
        [DllImport("kernel32.dll", SetLastError=true)] [return:MarshalAs(UnmanagedType.Bool)]
        private static extern bool SetInformationJobObject(IntPtr job, int kind, ref ExtendedLimit limits, uint length);
        [DllImport("kernel32.dll", SetLastError=true)] [return:MarshalAs(UnmanagedType.Bool)]
        private static extern bool QueryInformationJobObject(IntPtr job, int kind, out Accounting info, uint length, IntPtr returned);
        [DllImport("kernel32.dll", SetLastError=true)] [return:MarshalAs(UnmanagedType.Bool)]
        private static extern bool QueryInformationJobObject(IntPtr job, int kind, IntPtr info, uint length, IntPtr returned);
        [DllImport("kernel32.dll", SetLastError=true)] [return:MarshalAs(UnmanagedType.Bool)]
        private static extern bool AssignProcessToJobObject(IntPtr job, IntPtr process);
        [DllImport("kernel32.dll", SetLastError=true)] [return:MarshalAs(UnmanagedType.Bool)]
        private static extern bool TerminateJobObject(IntPtr job, uint exitCode);
        [DllImport("kernel32.dll", SetLastError=true)] [return:MarshalAs(UnmanagedType.Bool)]
        private static extern bool TerminateProcess(IntPtr process, uint exitCode);
        [DllImport("kernel32.dll", SetLastError=true)]
        private static extern uint WaitForSingleObject(IntPtr handle, uint milliseconds);
        [DllImport("kernel32.dll", SetLastError=true)] [return:MarshalAs(UnmanagedType.Bool)]
        private static extern bool GetExitCodeProcess(IntPtr process, out uint exitCode);
        [DllImport("kernel32.dll", SetLastError=true)]
        private static extern uint ResumeThread(IntPtr thread);
        [DllImport("kernel32.dll", SetLastError=true)] [return:MarshalAs(UnmanagedType.Bool)]
        private static extern bool CloseHandle(IntPtr handle);
        [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
        private static extern IntPtr CreateFileW(string path, uint access, uint share,
            ref SecurityAttributes attributes, uint disposition, uint flags, IntPtr template);
        [DllImport("kernel32.dll", SetLastError=true)] [return:MarshalAs(UnmanagedType.Bool)]
        private static extern bool InitializeProcThreadAttributeList(IntPtr list, int count, int flags, ref IntPtr size);
        [DllImport("kernel32.dll", SetLastError=true)] [return:MarshalAs(UnmanagedType.Bool)]
        private static extern bool UpdateProcThreadAttribute(IntPtr list, uint flags,
            IntPtr attribute, IntPtr value, IntPtr size, IntPtr previous, IntPtr returned);
        [DllImport("kernel32.dll")]
        private static extern void DeleteProcThreadAttributeList(IntPtr list);
        [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)] [return:MarshalAs(UnmanagedType.Bool)]
        private static extern bool CreateProcessW(string executable, StringBuilder commandLine,
            IntPtr processAttributes, IntPtr threadAttributes, [MarshalAs(UnmanagedType.Bool)] bool inherit,
            uint flags, IntPtr environment, string directory, ref StartupInfoEx startup,
            out ProcessInformation information);

        private static Win32Exception Failure(string operation)
        { return new Win32Exception(Marshal.GetLastWin32Error(), operation); }
        private static void Close(ref IntPtr handle)
        {
            IntPtr old = handle; handle = IntPtr.Zero;
            if (old != IntPtr.Zero && old != new IntPtr(-1)) CloseHandle(old);
        }
        private static IntPtr OpenStandard(string path, bool read)
        {
            SecurityAttributes attributes = new SecurityAttributes();
            attributes.Size = Marshal.SizeOf(typeof(SecurityAttributes));
            attributes.Inherit = true;
            IntPtr handle = CreateFileW(path, read ? 0x80000000u : 0x40000000u,
                1, ref attributes, read ? 3u : 1u, 0x80, IntPtr.Zero);
            if (handle == new IntPtr(-1)) throw Failure("CreateFile standard stream");
            return handle;
        }
        private static string EnvironmentBlock(IDictionary values)
        {
            List<string> entries = new List<string>();
            foreach (DictionaryEntry entry in values)
            {
                string key = Convert.ToString(entry.Key), value = Convert.ToString(entry.Value);
                if (key.Length == 0 || key.IndexOf('=') >= 0 || key.IndexOf('\0') >= 0 || value.IndexOf('\0') >= 0)
                    throw new ArgumentException("Invalid explicit environment entry");
                entries.Add(key + "=" + value);
            }
            entries.Sort(StringComparer.OrdinalIgnoreCase);
            return String.Join("\0", entries.ToArray()) + "\0\0";
        }

        public static OwnedProcess Start(string executable, string arguments, string directory,
            IDictionary environment, string stdoutPath, string stderrPath)
        {
            OwnedProcess child = new OwnedProcess();
            IntPtr input = IntPtr.Zero, attributes = IntPtr.Zero, handles = IntPtr.Zero;
            IntPtr environmentMemory = IntPtr.Zero;
            bool attributesReady = false;
            ProcessInformation information = new ProcessInformation();
            try
            {
                child.job = CreateJobObjectW(IntPtr.Zero, null);
                if (child.job == IntPtr.Zero) throw Failure("CreateJobObject");
                ExtendedLimit limits = new ExtendedLimit();
                limits.Basic.Flags = 0x2000; // JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
                if (!SetInformationJobObject(child.job, 9, ref limits, (uint)Marshal.SizeOf(typeof(ExtendedLimit))))
                    throw Failure("SetInformationJobObject");
                child.output = OpenStandard(stdoutPath, false);
                child.error = OpenStandard(stderrPath, false);
                input = OpenStandard("NUL", true);
                IntPtr size = IntPtr.Zero;
                InitializeProcThreadAttributeList(IntPtr.Zero, 1, 0, ref size);
                if (size == IntPtr.Zero) throw Failure("Size process attributes");
                attributes = Marshal.AllocHGlobal(size);
                if (!InitializeProcThreadAttributeList(attributes, 1, 0, ref size))
                    throw Failure("Initialize process attributes");
                attributesReady = true;
                handles = Marshal.AllocHGlobal(3 * IntPtr.Size);
                Marshal.Copy(new IntPtr[] { input, child.output, child.error }, 0, handles, 3);
                if (!UpdateProcThreadAttribute(attributes, 0, new IntPtr(0x20002), handles,
                    new IntPtr(3 * IntPtr.Size), IntPtr.Zero, IntPtr.Zero)) throw Failure("Restrict inherited handles");
                StartupInfoEx startup = new StartupInfoEx();
                startup.Basic.Size = Marshal.SizeOf(typeof(StartupInfoEx));
                startup.Basic.Flags = 0x100; // STARTF_USESTDHANDLES
                startup.Basic.Input = input; startup.Basic.Output = child.output; startup.Basic.Error = child.error;
                startup.Attributes = attributes;
                environmentMemory = Marshal.StringToHGlobalUni(EnvironmentBlock(environment));
                StringBuilder command = new StringBuilder("\"" + executable + "\" " + arguments);
                // Suspended + Unicode environment + extended startup + hidden window.
                if (!CreateProcessW(executable, command, IntPtr.Zero, IntPtr.Zero, true,
                    0x08080404, environmentMemory, directory, ref startup, out information))
                    throw Failure("CreateProcess suspended");
                child.process = information.Process; child.Id = information.ProcessId;
                if (!AssignProcessToJobObject(child.job, child.process))
                {
                    Win32Exception error = Failure("Assign suspended process to owned job");
                    if (!TerminateProcess(child.process, 0xE0000001))
                        throw Failure("Terminate unassigned suspended process");
                    if (WaitForSingleObject(child.process, 5000) != 0)
                        throw new InvalidOperationException("Unassigned suspended process did not finish termination");
                    throw error;
                }
                if (ResumeThread(information.Thread) == UInt32.MaxValue) throw Failure("Resume owned process");
                return child;
            }
            catch { child.Dispose(); throw; }
            finally
            {
                Close(ref information.Thread); Close(ref input);
                if (attributesReady) DeleteProcThreadAttributeList(attributes);
                if (attributes != IntPtr.Zero) Marshal.FreeHGlobal(attributes);
                if (handles != IntPtr.Zero) Marshal.FreeHGlobal(handles);
                if (environmentMemory != IntPtr.Zero) Marshal.FreeHGlobal(environmentMemory);
            }
        }
        public bool MainExited
        {
            get
            {
                uint result = WaitForSingleObject(process, 0);
                if (result == 0xFFFFFFFF) throw Failure("Wait process");
                return result == 0;
            }
        }
        public uint ActiveProcesses
        {
            get
            {
                Accounting info;
                if (!QueryInformationJobObject(job, 1, out info, (uint)Marshal.SizeOf(typeof(Accounting)), IntPtr.Zero))
                    throw Failure("Query owned processes");
                return info.Active;
            }
        }
        public uint ExitCode
        {
            get
            {
                if (!MainExited) throw new InvalidOperationException("Main process is still running");
                uint code; if (!GetExitCodeProcess(process, out code)) throw Failure("Read process exit code");
                return code;
            }
        }
        // Diagnostic membership only: reject an unexpectedly large process tree
        // instead of observing arbitrary PIDs outside the owned job.
        public bool ContainsProcess(uint id)
        {
            int bytes = 8 + 64 * IntPtr.Size;
            IntPtr list = Marshal.AllocHGlobal(bytes);
            try
            {
                if (!QueryInformationJobObject(job, 3, list, (uint)bytes, IntPtr.Zero))
                    throw Failure("Query owned process membership");
                int count = Marshal.ReadInt32(list, 4);
                if (count < 0 || count > 64) throw new InvalidOperationException("Unexpected owned process count");
                for (int index = 0; index < count; index++)
                    if (Marshal.ReadIntPtr(list, 8 + index * IntPtr.Size).ToInt64() == id) return true;
                return false;
            }
            finally { Marshal.FreeHGlobal(list); }
        }
        public void Terminate()
        { if (!TerminateJobObject(job, 0xE0000001)) throw Failure("Terminate owned process tree"); }
        public void CloseOutputHandles()
        {
            if (!MainExited || ActiveProcesses != 0) throw new InvalidOperationException("Output still belongs to active processes");
            Close(ref output); Close(ref error);
        }
        public void Dispose()
        {
            Close(ref job); // Kill-on-close also covers exceptions in the caller.
            Close(ref process); Close(ref output); Close(ref error);
            GC.SuppressFinalize(this);
        }
        ~OwnedProcess() { Dispose(); }
    }
}
