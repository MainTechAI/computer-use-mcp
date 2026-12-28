// Create exactly one AI Input root and remove only its own tree.
#include <windows.h>
#include <stdio.h>
#include <setupapi.h>
#include <newdev.h>
#include <cfgmgr32.h>
#include <initguid.h>
#include <devpkey.h>
#include <devguid.h>
#include <shlwapi.h>

#define HARDWARE L"ROOT\\MainTechAI_AIInput"
#define SERVICE_KEY L"SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\WUDF\\Services\\AIInput"
static const WCHAR instance[] = HARDWARE L"\\0000";
static WCHAR name[] = L"AI Input";

static int error(LPCWSTR action, DWORD code)
{
    WCHAR message[512] = {0};
    FormatMessageW(FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_IGNORE_INSERTS,
                   NULL, code, 0, message, ARRAYSIZE(message), NULL);
    fwprintf(stderr, L"AI Input could not %ls (0x%08lx). %ls\n", action, code, message);
    return 1;
}

// Wait for both the VHF child and its keyboard and two mouse collections.
static BOOL nameDevices(DEVINST root)
{
    DEVINST vhf, child;
    ULONG status, problem;
    if (CM_Get_DevNode_Status(&status, &problem, root, 0) || !(status & DN_STARTED) ||
        CM_Get_Child(&vhf, root, 0) || CM_Get_Child(&child, vhf, 0))
        return FALSE;
    DEVINST nodes[4] = {vhf, child};
    for (int i = 2; i < ARRAYSIZE(nodes); i++) {
        if (CM_Get_Sibling(&nodes[i], nodes[i-1], 0)) return FALSE;
    }
    for (int i = 0; i < ARRAYSIZE(nodes); i++) {
        if (CM_Get_DevNode_Status(&status, &problem, nodes[i], 0) || !(status & DN_STARTED) ||
            CM_Set_DevNode_PropertyW(nodes[i], &DEVPKEY_Device_FriendlyName,
                                    DEVPROP_TYPE_STRING, (BYTE *)name, sizeof(name), 0))
            return FALSE;
    }
    return TRUE;
}

static int removePackage(LPCWSTR inf)
{
    if (!SetupUninstallOEMInfW(inf, 0, NULL))
        return error(L"remove the driver package", GetLastError());

    // UMDF leaves empty service keys. Never remove a value or a populated key.
    SHDeleteEmptyKeyW(HKEY_LOCAL_MACHINE, SERVICE_KEY L"\\Parameters");
    SHDeleteEmptyKeyW(HKEY_LOCAL_MACHINE, SERVICE_KEY L"\\State");
    SHDeleteEmptyKeyW(HKEY_LOCAL_MACHINE, SERVICE_KEY);
    return 0;
}

static int install(HDEVINFO set, SP_DEVINFO_DATA *device)
{
    WCHAR inf[MAX_PATH], oem[MAX_PATH];
    DWORD length = GetModuleFileNameW(NULL, inf, ARRAYSIZE(inf));
    if (!length || length >= ARRAYSIZE(inf) || !PathRemoveFileSpecW(inf) ||
        !PathAppendW(inf, L"AIInput.inf"))
        return error(L"locate AIInput.inf", ERROR_BAD_PATHNAME);

    // Stage first. A rejected signature must not leave an empty root device.
    BOOL staged = SetupCopyOEMInfW(inf, NULL, SPOST_PATH, SP_COPY_NOOVERWRITE,
                                   oem, ARRAYSIZE(oem), NULL, NULL);
    if (!staged && GetLastError() != ERROR_FILE_EXISTS)
        return error(L"stage the signed driver package", GetLastError());

    static const WCHAR ids[] = HARDWARE L"\0";
    if (!SetupDiCreateDeviceInfoW(set, instance, &GUID_DEVCLASS_HIDCLASS, name, NULL, 0, device) ||
        !SetupDiSetDeviceRegistryPropertyW(set, device, SPDRP_HARDWAREID, (const BYTE *)ids, sizeof(ids)) ||
        !SetupDiCallClassInstaller(DIF_REGISTERDEVICE, set, device)) {
        int result = error(L"register the device", GetLastError());
        if (staged) removePackage(PathFindFileNameW(oem));
        return result;
    }

    BOOL reboot = FALSE;
    if (UpdateDriverForPlugAndPlayDevicesW(NULL, HARDWARE, inf, 0, &reboot)) {
        if (reboot) {
            wprintf(L"Restart Windows and run install again to finish setting up AI Input.\n");
            return 3010;
        }
        for (int i = 0; i < 80; i++) {
            if (nameDevices(device->DevInst)) {
                wprintf(L"AI Input installed.\n");
                return 0;
            }
            Sleep(125);
        }
        error(L"start all devices", ERROR_DEVICE_NOT_AVAILABLE);
    } else {
        error(L"install the driver", GetLastError());
    }
    if (!DiUninstallDevice(GetDesktopWindow(), set, device, 0, &reboot))
        return error(L"undo device registration", GetLastError());
    if (staged) removePackage(PathFindFileNameW(oem));
    return 1;
}

static int uninstall(HDEVINFO set, SP_DEVINFO_DATA *device)
{
    DEVPROPTYPE type;
    WCHAR inf[MAX_PATH], provider[MAX_PATH];
    if (!SetupDiGetDevicePropertyW(set, device, &DEVPKEY_Device_DriverInfPath, &type,
                                   (BYTE *)inf, sizeof(inf), NULL, 0) ||
        !SetupDiGetDevicePropertyW(set, device, &DEVPKEY_Device_DriverProvider, &type,
                                   (BYTE *)provider, sizeof(provider), NULL, 0))
        return error(L"identify the installed package", GetLastError());
    if (_wcsicmp(provider, L"MainTechAI") || !PathMatchSpecW(inf, L"oem*.inf") ||
        !PathIsFileSpecW(inf))
        return error(L"verify ownership of the package", ERROR_INVALID_DATA);

    BOOL reboot = FALSE;
    if (!DiUninstallDevice(GetDesktopWindow(), set, device, 0, &reboot))
        return error(L"remove the devices", GetLastError());
    if (removePackage(inf)) return 1;
    // Windows Installer takes any other exit code for a failure and would put
    // the driver back, although only the restart is missing.
    wprintf(reboot ? L"Restart Windows to finish removing AI Input.\n" : L"AI Input removed.\n");
    return 0;
}

static int setup(HDEVINFO set, BOOL remove)
{
    SP_DEVINFO_DATA device = {sizeof(device)};
    if (!SetupDiOpenDeviceInfoW(set, instance, NULL, 0, &device)) {
        DWORD code = GetLastError();
        if (code != ERROR_NO_SUCH_DEVINST) return error(L"check for the device", code);
        if (!remove) return install(set, &device);
        wprintf(L"AI Input is not installed.\n");
        return 0;
    }
    WCHAR ids[MAX_DEVICE_ID_LEN];
    if (!SetupDiGetDeviceRegistryPropertyW(set, &device, SPDRP_HARDWAREID, NULL,
                                           (BYTE *)ids, sizeof(ids), NULL) ||
        _wcsicmp(ids, HARDWARE))
        return error(L"verify the hardware ID", ERROR_INVALID_DATA);
    if (remove) return uninstall(set, &device);
    if (!nameDevices(device.DevInst)) return error(L"start the installed driver", ERROR_DEVICE_NOT_AVAILABLE);
    wprintf(L"AI Input is already installed. Uninstall it first to change versions.\n");
    return 0;
}

int wmain(int argc, WCHAR **argv)
{
    if (argc != 2 || (_wcsicmp(argv[1], L"install") && _wcsicmp(argv[1], L"uninstall"))) {
        fwprintf(stderr, L"Usage: \"AI Input.exe\" install | uninstall\n");
        return 1;
    }
    HDEVINFO set = SetupDiCreateDeviceInfoList(&GUID_DEVCLASS_HIDCLASS, NULL);
    if (set == INVALID_HANDLE_VALUE) return error(L"open the device list", GetLastError());
    int result = setup(set, !_wcsicmp(argv[1], L"uninstall"));
    SetupDiDestroyDeviceInfoList(set);
    return result;
}
