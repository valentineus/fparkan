param(
    [Parameter(Mandatory)]
    [ValidatePattern('^[a-zA-Z0-9][a-zA-Z0-9_.-]*\.dll$')]
    [string]$Module,

    [Parameter(Mandatory)]
    [ValidatePattern('^[a-fA-F0-9]{1,8}$')]
    [string]$Entry,

    [Parameter(Mandatory)]
    [ValidatePattern('^[a-fA-F0-9]{1,8}$')]
    [string]$MemoryRva,

    [Parameter(Mandatory)]
    [string]$GogRoot
)

$ErrorActionPreference = 'Stop'
if ([IntPtr]::Size -ne 4) {
    throw 'InvokeOriginal.ps1 requires 32-bit Windows PowerShell.'
}

$manifest = Join-Path $PSScriptRoot '../../docs/reference/original-binaries.md'
$pattern = '^\s*\|\s*`' + [regex]::Escape($Module) + '`\s*\|\s*\d+\s*\|\s*`([a-fA-F0-9]{64})`\s*\|\s*$'
$hashes = @(foreach ($line in (Get-Content -LiteralPath $manifest -Encoding UTF8)) {
    $match = [regex]::Match($line, $pattern)
    if ($match.Success) {
        $match.Groups[1].Value
    }
})
if ($hashes.Count -ne 1) {
    throw "Expected one GOG SHA-256 for $Module in $manifest. Found $($hashes.Count)."
}

$path = [IO.Path]::GetFullPath([IO.Path]::Combine($GogRoot, $Module))
$sha = [Security.Cryptography.SHA256]::Create()
try {
    $actualHash = [BitConverter]::ToString($sha.ComputeHash([IO.File]::ReadAllBytes($path))).Replace('-', '')
} finally {
    $sha.Dispose()
}
if ($actualHash -ne $hashes[0]) {
    throw "SHA-256 mismatch for ${Module}. Expected $($hashes[0]), found $actualHash."
}

Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Globalization;
using System.Runtime.InteropServices;

public static class FparkanOriginalOracle
{
    private const uint DontResolveDllReferences = 1;

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true, SetLastError = true)]
    private static extern IntPtr LoadLibraryExW(string fileName, IntPtr reserved, uint flags);

    [DllImport("kernel32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool FreeLibrary(IntPtr module);

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate uint OriginalEntry();

    public static void Run(string path, int entryRva, int memoryRva)
    {
        // Read through EOF before writing results so the two process pipes cannot block each other.
        List<byte[]> inputs = ReadInputs();
        int memorySize = 0;
        foreach (byte[] input in inputs) {
            memorySize = Math.Max(memorySize, input.Length);
        }

        IntPtr module = LoadLibraryExW(path, IntPtr.Zero, DontResolveDllReferences);
        if (module == IntPtr.Zero) {
            throw new Win32Exception(Marshal.GetLastWin32Error(), "LoadLibraryExW failed for " + path);
        }

        try {
            int peHeader = Marshal.ReadInt32(module, 0x3c);
            int imageSize = Marshal.ReadInt32(module, peHeader + 0x50);
            if (entryRva <= 0 || entryRva >= imageSize || memoryRva < 0
                || memoryRva >= imageSize || memorySize > imageSize - memoryRva) {
                throw new ArgumentOutOfRangeException("RVA", "Entry or memory falls outside the PE image.");
            }
            var entry = (OriginalEntry)Marshal.GetDelegateForFunctionPointer(
                IntPtr.Add(module, entryRva), typeof(OriginalEntry));
            RunVectors(entry, IntPtr.Add(module, memoryRva), memorySize, inputs);
        } finally {
            if (!FreeLibrary(module)) {
                throw new Win32Exception(Marshal.GetLastWin32Error(), "FreeLibrary failed for " + path);
            }
        }
    }

    private static List<byte[]> ReadInputs()
    {
        var inputs = new List<byte[]>();
        string line;
        while ((line = Console.ReadLine()) != null) {
            if (line.Length % 2 != 0) {
                throw new FormatException("Input vectors must contain whole hexadecimal bytes.");
            }
            byte[] input = new byte[line.Length / 2];
            for (int i = 0; i < input.Length; i++) {
                input[i] = byte.Parse(line.Substring(i * 2, 2),
                    NumberStyles.AllowHexSpecifier, CultureInfo.InvariantCulture);
            }
            inputs.Add(input);
        }
        return inputs;
    }

    private static void RunVectors(OriginalEntry entry, IntPtr memory, int memorySize, List<byte[]> inputs)
    {
        byte[] initial = new byte[memorySize];
        Marshal.Copy(memory, initial, 0, initial.Length);
        foreach (byte[] input in inputs) {
            try {
                Marshal.Copy(input, 0, memory, input.Length);
                uint result = entry();
                byte[] output = new byte[input.Length];
                Marshal.Copy(memory, output, 0, output.Length);
                Console.WriteLine("{0:x8}\t{1}", result, BitConverter.ToString(output).Replace("-", ""));
            } finally {
                Marshal.Copy(initial, 0, memory, initial.Length);
            }
        }
    }
}
'@

[FparkanOriginalOracle]::Run($path, [Convert]::ToInt32($Entry, 16), [Convert]::ToInt32($MemoryRva, 16))
