Set-StrictMode -Version Latest
Import-Module "$PSHOME/Modules/Microsoft.PowerShell.Security/Microsoft.PowerShell.Security.psd1" -ErrorAction Stop
Import-Module "$PSHOME/Modules/Microsoft.PowerShell.Utility/Microsoft.PowerShell.Utility.psd1" -ErrorAction Stop

function Get-CertificateSha256($Certificate) {
    $hash = [Security.Cryptography.SHA256]::Create()
    try { [BitConverter]::ToString($hash.ComputeHash($Certificate.RawData)).Replace('-', '') }
    finally { $hash.Dispose() }
}

function Get-WindowsTrustResult([string]$Path) {
    if (-not ('LinguaDesk.FileTrust' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

namespace LinguaDesk {
    public static class FileTrust {
        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        struct FileInfo {
            public uint Size;
            [MarshalAs(UnmanagedType.LPWStr)] public string Path;
            public IntPtr File, KnownSubject;
        }
        [StructLayout(LayoutKind.Sequential)]
        struct TrustData {
            public uint Size;
            public IntPtr PolicyData, SipData;
            public uint UIChoice, RevocationChecks, UnionChoice;
            public IntPtr FileInfo;
            public uint StateAction;
            public IntPtr StateData, URLReference;
            public uint ProviderFlags, UIContext;
            public IntPtr SignatureSettings;
        }
        [DllImport("wintrust.dll", ExactSpelling = true)]
        static extern uint WinVerifyTrust(IntPtr hwnd, ref Guid action, ref TrustData data);

        public static string Verify(string path) {
            var action = new Guid("00AAC56B-CD44-11D0-8CC2-00C04FC295EE");
            var file = new FileInfo { Size = (uint)Marshal.SizeOf(typeof(FileInfo)), Path = path };
            IntPtr ptr = Marshal.AllocHGlobal((int)file.Size);
            Marshal.StructureToPtr(file, ptr, false);
            try {
                var data = new TrustData {
                    Size = (uint)Marshal.SizeOf(typeof(TrustData)), UIChoice = 2,
                    UnionChoice = 1, FileInfo = ptr, ProviderFlags = 0x1000
                };
                return WinVerifyTrust(new IntPtr(-1), ref action, ref data).ToString("X8");
            } finally {
                Marshal.DestroyStructure(ptr, typeof(FileInfo));
                Marshal.FreeHGlobal(ptr);
            }
        }
    }
}
'@
    }
    [LinguaDesk.FileTrust]::Verify((Get-Item -LiteralPath $Path -ErrorAction Stop).FullName)
}

function Assert-ReleaseSignature([string]$Path, [string]$CertificateSha256, [switch]$AllowUntrustedRoot) {
    $signature = Get-AuthenticodeSignature -LiteralPath $Path
    if (-not $signature.SignerCertificate -or
        (Get-CertificateSha256 $signature.SignerCertificate) -ne $CertificateSha256) {
        throw "Missing signature or unexpected signer: $Path"
    }
    $trust = Get-WindowsTrustResult $Path
    # CERT_E_UNTRUSTEDROOT is expected before the explicit trust step. All
    # other errors, including TRUST_E_BAD_DIGEST, are always rejected.
    if ($trust -ne '00000000' -and -not ($AllowUntrustedRoot -and $trust -eq '800B0109')) {
        throw "Authenticode verification failed (0x$trust): $Path"
    }
    Write-Host "Verified: $([IO.Path]::GetFileName($Path)) (WinVerifyTrust 0x$trust)"
}
