using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Security.Cryptography;

// From the repository root in PowerShell
// $d = Join-Path (Get-Location) 'target/oracle/ai-schedule'
// New-Item -ItemType Directory -Force -Path $d | Out-Null
// & "$env:WINDIR\Microsoft.NET\Framework\v4.0.30319\csc.exe" /nologo /platform:x86 "/out:$d\ai_schedule.exe" (Resolve-Path 'tools/oracle/ai_schedule.cs').Path
// if ($LASTEXITCODE -ne 0) { throw 'Compilation failed' }
// $output = & "$d\ai_schedule.exe" 'C:\GOG Games\Parkan - Iron Strategy\ai.dll'
// if ($LASTEXITCODE -ne 0) { throw 'Oracle failed' }
// $output | Set-Content -Encoding ascii "$d\ai-schedule.tsv"
internal static class AiScheduleOracle
{
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern IntPtr LoadLibraryEx(string path, IntPtr file, uint flags);

    [UnmanagedFunctionPointer(CallingConvention.ThisCall)]
    delegate void Submit(IntPtr queue, int kind, float priority, uint increment,
        uint word3, uint key0, uint key1, uint payload, IntPtr name);

    [UnmanagedFunctionPointer(CallingConvention.ThisCall)]
    delegate void RecordCall(IntPtr record);

    static IntPtr Alloc(int size)
    {
        var p = Marshal.AllocHGlobal(size);
        Marshal.Copy(new byte[size], 0, p, size);
        return p;
    }

    static uint Read(IntPtr p, int offset)
    {
        return unchecked((uint)Marshal.ReadInt32(p, offset));
    }

    static void Write(IntPtr p, int offset, uint value)
    {
        Marshal.WriteInt32(p, offset, unchecked((int)value));
    }

    static byte[] Bytes(IntPtr p, int size)
    {
        var bytes = new byte[size];
        Marshal.Copy(p, bytes, 0, size);
        return bytes;
    }

    static void Snapshot(string phase, IntPtr ai, IntPtr records)
    {
        int count = Marshal.ReadInt32(ai, 0xa4);
        Console.WriteLine("S\t{0}\t{1}", phase, count);
        for (int i = 0; i < count; i++)
        {
            var r = IntPtr.Add(records, 100 * i);
            Console.WriteLine("R\t{0}\t{1}\t{2:x8}\t{3:x8}\t{4:x8}\t{5:x8}\t{6:x8}\t{7:x8}\t{8:x8}\t{9:x8}\t{10:x8}",
                phase, i, Read(r, 0), Read(r, 4), Read(r, 8), Read(r, 0xc), Read(r, 0x14),
                Read(r, 0x24), Read(r, 0x28), Read(r, 0x2c), Read(r, 0x18));
        }
    }

    static void CheckSubmission(string phase, IntPtr records, byte[] before, int slot, bool equal)
    {
        var after = Bytes(records, 800);
        int changed = 0;
        for (int i = 0; i < after.Length; i++)
        {
            if (before[i] == after[i]) continue;
            int offset = i % 100;
            bool allowed = equal && i / 100 == slot &&
                ((offset >= 0x0c && offset < 0x10) || (offset >= 0x14 && offset < 0x18) ||
                 (offset >= 0x24 && offset < 0x28));
            if (!allowed)
                throw new InvalidOperationException(String.Format("{0}: slot {1} offset {2:x2} {3:x2}->{4:x2}",
                    phase, i / 100, offset, before[i], after[i]));
            changed++;
            Console.WriteLine("B\t{0}\t{1}\t{2:x2}\t{3:x2}\t{4:x2}", phase, i / 100, offset, before[i], after[i]);
        }
        Console.WriteLine("V\t{0}\t{1}", phase, changed);
    }

    static void CounterCase(RecordCall refresh, string name, uint counter, uint step, int count)
    {
        // 0x5070 is a leaf that reads +0x24/+0x28 and writes only +0x24.
        // A 100-byte buffer therefore suffices without a record constructor.
        var p = Alloc(100);
        try
        {
            var pattern = new byte[100];
            for (int i = 0; i < pattern.Length; i++) pattern[i] = unchecked((byte)(i * 37 + 0x5a));
            Marshal.Copy(pattern, 0, p, 100);
            Write(p, 0x24, counter);
            Write(p, 0x28, step);
            for (int n = 0; n < count; n++)
            {
                var before = Bytes(p, 100);
                uint old = Read(p, 0x24);
                uint increment = Read(p, 0x28);
                refresh(p);
                var after = Bytes(p, 100);
                for (int i = 0; i < 100; i++)
                    if ((i < 0x24 || i >= 0x28) && before[i] != after[i])
                        throw new InvalidOperationException(String.Format("{0}: changed byte {1:x2}", name, i));
                Console.WriteLine("C\t{0}\t{1}\t{2:x8}\t{3:x8}\t{4:x8}", name, n, old, increment, Read(p, 0x24));
            }
        }
        finally
        {
            Marshal.FreeHGlobal(p);
        }
    }

    static void Main(string[] args)
    {
        if (args.Length != 1 || IntPtr.Size != 4) throw new InvalidOperationException("x86 ai.dll required");
        using (var sha = SHA256.Create())
        {
            var hash = BitConverter.ToString(sha.ComputeHash(File.ReadAllBytes(args[0]))).Replace("-", "");
            if (hash != "C19CD6CD31CD2896F8C4BA0F0E700DD3408AEC8182DAAF4863D98A7D233A2ABC")
                throw new InvalidOperationException("Unexpected ai.dll SHA-256");
        }
        var dll = LoadLibraryEx(args[0], IntPtr.Zero, 8);
        if (dll == IntPtr.Zero) throw new InvalidOperationException("LoadLibraryEx: " + Marshal.GetLastWin32Error());
        var submit = (Submit)Marshal.GetDelegateForFunctionPointer(IntPtr.Add(dll, 0x59f0), typeof(Submit));
        var initialize = (RecordCall)Marshal.GetDelegateForFunctionPointer(IntPtr.Add(dll, 0x4be0), typeof(RecordCall));
        var age = (RecordCall)Marshal.GetDelegateForFunctionPointer(IntPtr.Add(dll, 0x4ee0), typeof(RecordCall));
        var refresh = (RecordCall)Marshal.GetDelegateForFunctionPointer(IntPtr.Add(dll, 0x5070), typeof(RecordCall));
        CounterCase(refresh, "zero", 0, 0, 1);
        CounterCase(refresh, "preserve", 0x13579bdf, 0, 1);
        CounterCase(refresh, "signed", 0x7fffffff, 1, 1);
        CounterCase(refresh, "wrap", 0xffffffff, 1, 1);
        CounterCase(refresh, "high", 0x80000001, 0x80000002, 1);
        CounterCase(refresh, "max", 0xffffffff, 0xffffffff, 1);
        CounterCase(refresh, "sequence", 0xfffffffe, 1, 3);
        var ai = Alloc(0x9e0);
        var records = Alloc(800);
        try
        {
            for (int i = 0; i < 8; i++) initialize(IntPtr.Add(records, 100 * i));
            Write(ai, 0xa4, 0);
            Write(ai, 0xa8, 8);
            Marshal.WriteIntPtr(ai, 0xac, records);
            Write(ai, 0xb0, 8);
            Write(ai, 0xb4 + 3 * 4, 103);
            Write(ai, 0x244 + 3 * 4, 203);
            Action<uint, uint, float, uint> add = (key, payload, weight, increment) =>
                submit(IntPtr.Add(ai, 0x7c), 3, weight, increment, 1, key, 0, payload, IntPtr.Zero);
            add(0x80000010, 101, 1.0f, 1);
            add(0x80000020, 102, 1.0f, 1);
            add(0x80000030, 103, 1.0f, 1);
            Snapshot("before", ai, records);
            age(IntPtr.Add(records, 100));
            Snapshot("aged", ai, records);
            add(0x80000040, 104, 1.0f, 1);
            Snapshot("inserted", ai, records);
            add(0x80000050, 105, 1.0f, 1);
            add(0x80000060, 106, 1.0f, 1);
            Snapshot("extended", ai, records);
            age(IntPtr.Add(records, 100));
            age(IntPtr.Add(records, 300));
            Snapshot("holes", ai, records);
            var before = Bytes(records, 800);
            add(0x80000060, 206, 1.0f, 99);
            CheckSubmission("hit", records, before, 4, true);
            Snapshot("hit", ai, records);
            before = Bytes(records, 800);
            add(0x80000060, 306, 0.5f, 88);
            CheckSubmission("rejected", records, before, 4, false);
            Snapshot("rejected", ai, records);
            add(0x80000070, 107, 1.0f, 1);
            Snapshot("g", ai, records);
            add(0x80000080, 108, 1.0f, 1);
            Snapshot("h", ai, records);
        }
        finally
        {
            Marshal.FreeHGlobal(records);
            Marshal.FreeHGlobal(ai);
        }
    }
}
