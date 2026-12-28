# AI Input for Windows

AI Input is an optional virtual keyboard and mouse for [driver mode](../../../docs/REFERENCE.md#ai-input). It runs in user mode. It doesn't filter physical devices, borrow a USB vendor or product ID, log input or use the network.

## Install and remove

Use a **signed release** of `AI Input.msi` on x64 Windows. The source build is unsigned. We tested Windows 11 x64 in a VM. The INF also targets Windows 10 x64 from build 19041, which still needs testing. ARM64 has no build yet.

1. Close your MCP clients. In PowerShell, run `Get-AuthenticodeSignature '.\AI Input.msi' | Format-List Status,SignerCertificate`. Check for `Valid` and compare the publisher with the release announcement.
2. Open the MSI and approve elevation. If Windows asks about a driver publisher, check that name as well. Stop if Windows cannot verify the publisher. You should never have to install a certificate or weaken Windows security.
3. Set `COMPUTER_USE_INPUT=driver` in your MCP client's server environment and restart the client. Check `computer_status` for `AI Input` and `ready: true`. Leave the server at normal user privileges.
4. To remove it, close the clients, remove that environment setting and uninstall **AI Input** under **Settings → Apps**. Use the installer to remove all five device entries together.

## Build

Use x64 Windows, Visual Studio 2022 with Desktop development with C++, Windows SDK 10.0.26100.0, Windows PowerShell and the .NET 8 runtime. From the repository root, choose a writable output directory outside the checkout.

```powershell
.\native\windows\driver\build.ps1 -OutDir K:\ai-input-driver-work\build
```

The script verifies pinned NuGet downloads of the [x64 WDK](https://www.nuget.org/packages/Microsoft.Windows.WDK.x64/10.0.26100.6584) and [WiX](https://www.nuget.org/packages/wix/4.0.6) and extracts them in that directory. It runs MSVC analysis, InfVerif (`/w` and `/h`), ApiValidator and Inf2Cat. It builds the files in the `AI Input` subdirectory and an unsigned `AI Input.msi` beside it. Nothing is installed.

For development, use a disposable Windows VM and keep test keys and trust changes inside it. Test as a normal user in the console session. Check device names and removal, held keys and buttons when the server is killed, and cursor positions on each display. Test the release on a clean system without test trust.

To check concurrent opens and invalid reports, close the server and run this one test **inside the VM** with the driver installed.

```powershell
cargo test --locked --manifest-path rust\Cargo.toml --bin desktop-control device::native::aiinput::tests::simultaneous_opens_admit_one_client -- --exact --ignored
```

## Interface v1

The UMDF 2 driver is an upper filter on its own `ROOT\MainTechAI_AIInput\0000` device. Windows supplies the [reflector](https://learn.microsoft.com/en-us/windows-hardware/drivers/wdf/adding-the-reflector) and [Virtual HID Framework](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/vhf/ns-vhf-_vhf_config). The control interface is `{45f0c0f0-11e6-40fc-bdd7-d1136b44b1f9}`. It accepts a single read/write client at medium integrity or higher in the active console session. Any such program can be that client. The MCP server enforces its own window, privilege and lock-screen checks.

Both requests use buffered I/O. All sizes are exact. Integers are little-endian.

| Request | Input | Output |
| --- | --- | --- |
| `0x22e000` | None | 32-bit version, currently 1. Query on every open and stop on an unknown version. |
| `0x22e004` | One v1 report, including its ID | None |

[reports.h](reports.h) defines the descriptor and validation. Report 1 carries modifiers, a zero byte and six keyboard usages. Report 3 carries buttons, relative X/Y, wheel and pan. Report 4 carries absolute X/Y in 0–32767 with zero padding. [Windows restricts absolute HID input to the primary display](https://learn.microsoft.com/en-us/windows/win32/gdi/multiple-monitor-applications-on-different-systems). The server uses relative input and verifies the cursor elsewhere. File cleanup sends neutral reports for any held keys or buttons, including after process death. The driver tracks only whether each device needs a release.

## Signing for release

- **Windows 10 and 11 x64 desktop.** [Microsoft's PnP policy](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/pnp-device-installation-signing-requirements--windows-vista-and-later-) allows a WHQL catalog or one signed with a trusted commercial release certificate. This package supplies a UMDF DLL and no kernel binary. A standard Authenticode code-signing certificate can cover direct distribution on ordinary x64 desktops. Microsoft recommends WHQL when available. Machine policy can be stricter.
- **ARM64 and S mode.** The same policy requires WHQL for architectures other than x86/AMD64 and cites Windows 10 S mode. Budget for an ARM64 build, hardware testing, HLK results and [Windows Hardware Compatibility Program certification](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/driver-signing-offerings). Microsoft describes attestation as testing only and excludes it from retail Windows Update.
- **Eligibility.** [Hardware program enrollment](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/hardware-program-register) requires a verified organization, an Entra global administrator, a legal contact and an EV certificate. Keep a [valid EV certificate linked to the account](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/code-signing-reqs) for submissions. Microsoft doesn't promise acceptance of an individual applicant.
- **Cost.** In December 2026, SSL.com listed [individual](https://www.ssl.com/products/software-integrity/code-signing/iv/) and [organization](https://www.ssl.com/products/software-integrity/code-signing/ov/) code signing at US$129/year, [organization EV](https://www.ssl.com/products/software-integrity/code-signing/ev/) at $349/year and [sole proprietor EV](https://www.ssl.com/products/software-integrity/code-signing/ev-sole-proprietor/) at $359/year. Budget separately for secure key storage or cloud signing and any lab testing. For example, SSL.com listed a $379 hardware token for organization signing. Confirm EV compatibility with the issuer before buying a token.
- **Packaging.** Sign and timestamp the DLL before generating the final catalog. Rerun Inf2Cat with the arguments in [build.ps1](build.ps1), then sign and timestamp the catalog or use the certified package returned by Microsoft. Sign the setup executable separately. Run the same build command with `-PackOnly` to package those exact files, then sign and timestamp the MSI. Use `signtool sign /d "AI Input"` with your signing options for the executable and MSI. Without that description, the elevation prompt in our VM showed a temporary MSI filename. Verify the final package on a clean PC.
- **Without a trusted signature.** [Windows signature and trust policy](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/signature-categories-and-driver-installation) determines whether Windows warns about an unknown publisher or blocks installation. In our Windows 11 VM the unsigned MSI failed and rolled back.
