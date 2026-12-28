// AI Input. UMDF 2 above Windows' Virtual HID Framework on our own root device.
#define WIN32_NO_STATUS
#include <windows.h>
#undef WIN32_NO_STATUS
#include <wdf.h>
#include <vhf.h>
#include "reports.h"

static const GUID interfaceId = {
    0x45f0c0f0, 0x11e6, 0x40fc, {0xbd,0xd7,0xd1,0x13,0x6b,0x44,0xb1,0xf9}
};

#define ACCESS (FILE_READ_DATA | FILE_WRITE_DATA)
#define AI_VERSION CTL_CODE(FILE_DEVICE_UNKNOWN, 0x800, METHOD_BUFFERED, ACCESS)
#define AI_SEND_V1 CTL_CODE(FILE_DEVICE_UNKNOWN, 0x801, METHOD_BUFFERED, ACCESS)

typedef struct {
    SRWLOCK lock;
    WDFIOTARGET target;
    VHFHANDLE hid;
    WDFFILEOBJECT owner;
    DWORD session, pid;
    BOOL ready, keys, buttons;
} DEVICE;
WDF_DECLARE_CONTEXT_TYPE_WITH_NAME(DEVICE, context)

DRIVER_INITIALIZE DriverEntry;
EVT_WDF_DRIVER_DEVICE_ADD addDevice;
EVT_WDF_DEVICE_PREPARE_HARDWARE start;
EVT_WDF_DEVICE_RELEASE_HARDWARE stop;
EVT_WDF_DEVICE_FILE_CREATE openClient;
EVT_WDF_FILE_CLEANUP closeClient;
EVT_WDF_IO_QUEUE_IO_DEVICE_CONTROL control;
EVT_WDF_IO_QUEUE_IO_DEFAULT reject;
EVT_WDF_REQUEST_IMPERSONATE checkToken;

NTSTATUS DriverEntry(PDRIVER_OBJECT object, PUNICODE_STRING path)
{
    WDF_DRIVER_CONFIG config;
    WDF_DRIVER_CONFIG_INIT(&config, addDevice);
    return WdfDriverCreate(object, path, WDF_NO_OBJECT_ATTRIBUTES, &config, WDF_NO_HANDLE);
}

NTSTATUS addDevice(WDFDRIVER driver, PWDFDEVICE_INIT init)
{
    UNREFERENCED_PARAMETER(driver);
    WdfFdoInitSetFilter(init);
    WDF_PNPPOWER_EVENT_CALLBACKS pnp;
    WDF_PNPPOWER_EVENT_CALLBACKS_INIT(&pnp);
    pnp.EvtDevicePrepareHardware = start;
    pnp.EvtDeviceReleaseHardware = stop;
    WdfDeviceInitSetPnpPowerEventCallbacks(init, &pnp);

    WDF_FILEOBJECT_CONFIG files;
    WDF_FILEOBJECT_CONFIG_INIT(&files, openClient, NULL, closeClient);
    files.AutoForwardCleanupClose = WdfFalse;
    WdfDeviceInitSetFileObjectConfig(init, &files, WDF_NO_OBJECT_ATTRIBUTES);

    WDF_OBJECT_ATTRIBUTES attr;
    WDF_OBJECT_ATTRIBUTES_INIT_CONTEXT_TYPE(&attr, DEVICE);
    WDFDEVICE device;
    NTSTATUS status = WdfDeviceCreate(&init, &attr, &device);
    if (!NT_SUCCESS(status)) return status;
    InitializeSRWLock(&context(device)->lock);

    WDF_IO_QUEUE_CONFIG queue;
    WDF_IO_QUEUE_CONFIG_INIT_DEFAULT_QUEUE(&queue, WdfIoQueueDispatchSequential);
    queue.PowerManaged = WdfTrue;
    queue.EvtIoDeviceControl = control;
    queue.EvtIoDefault = reject;
    status = WdfIoQueueCreate(device, &queue, WDF_NO_OBJECT_ATTRIBUTES, WDF_NO_HANDLE);
    if (!NT_SUCCESS(status)) return status;
    return WdfDeviceCreateDeviceInterface(device, &interfaceId, NULL);
}

NTSTATUS start(WDFDEVICE device, WDFCMRESLIST raw, WDFCMRESLIST translated)
{
    UNREFERENCED_PARAMETER(raw);
    UNREFERENCED_PARAMETER(translated);
    DEVICE *d = context(device);
    NTSTATUS status = WdfIoTargetCreate(device, WDF_NO_OBJECT_ATTRIBUTES, &d->target);
    if (!NT_SUCCESS(status)) return status;

    WDF_IO_TARGET_OPEN_PARAMS params;
    WDF_IO_TARGET_OPEN_PARAMS_INIT_OPEN_BY_FILE(&params, NULL);
    status = WdfIoTargetOpen(d->target, &params);
    if (!NT_SUCCESS(status)) return status;
    HANDLE handle = WdfIoTargetWdmGetTargetFileHandle(d->target);
    if (!handle) return STATUS_INVALID_HANDLE;

    static WCHAR instance[] = L"MainTechAI_AIInput";
    VHF_CONFIG config;
    VHF_CONFIG_INIT(&config, handle, sizeof(descriptor), descriptor);
    config.VersionNumber = 1;
    config.InstanceID = instance;
    config.InstanceIDLength = sizeof(instance);
    VHFHANDLE hid;
    status = VhfCreate(&config, &hid);
    if (!NT_SUCCESS(status)) return status;
    status = VhfStart(hid);
    if (!NT_SUCCESS(status)) {
        VhfDelete(hid, TRUE);
        return status;
    }
    AcquireSRWLockExclusive(&d->lock);
    d->hid = hid;
    ReleaseSRWLockExclusive(&d->lock);
    return STATUS_SUCCESS;
}

NTSTATUS stop(WDFDEVICE device, WDFCMRESLIST translated)
{
    UNREFERENCED_PARAMETER(translated);
    DEVICE *d = context(device);
    AcquireSRWLockExclusive(&d->lock);
    VHFHANDLE hid = d->hid;
    d->hid = NULL;
    d->ready = d->keys = d->buttons = FALSE;
    ReleaseSRWLockExclusive(&d->lock);
    if (hid) VhfDelete(hid, TRUE);
    if (d->target) WdfObjectDelete(d->target);
    d->target = NULL;
    return STATUS_SUCCESS;
}

static NTSTATUS submit(DEVICE *d, UCHAR *bytes, ULONG length)
{
    HID_XFER_PACKET packet = {bytes, length, bytes[0]};
    NTSTATUS status = VhfReadReportSubmit(d->hid, &packet);
    // Keep no keystrokes. On failure assume either state might have arrived.
    if (bytes[0] == Keyboard) {
        BOOL down = bytes[1] != 0;
        for (int i = 3; i < 9; i++) down |= bytes[i] != 0;
        if (down || NT_SUCCESS(status)) d->keys = down;
    } else if (bytes[0] == Mouse && (bytes[1] || NT_SUCCESS(status))) {
        d->buttons = bytes[1] != 0;
    }
    return status;
}

static void release(DEVICE *d)
{
    UCHAR keys[9] = {Keyboard};
    UCHAR buttons[8] = {Mouse};
    // Retry a failed release without delaying the other device or hanging cleanup.
    for (int i = 0; i < 3 && (d->keys || d->buttons); i++) {
        if (d->keys) submit(d, keys, sizeof(keys));
        if (d->buttons) submit(d, buttons, sizeof(buttons));
    }
}

// The device ACL admits console logons. Check the caller's actual session
// and integrity as well, including handles opened with no requested access.
void checkToken(WDFREQUEST request, PVOID result)
{
    UNREFERENCED_PARAMETER(request);
    HANDLE token;
    if (!result || !OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, TRUE, &token)) return;
    BYTE console[SECURITY_MAX_SID_SIZE];
    BOOL member;
    DWORD session, size = sizeof(console);
    struct {
        TOKEN_MANDATORY_LABEL label;
        UCHAR sid[SECURITY_MAX_SID_SIZE];
    } level;
    if (CreateWellKnownSid(WinConsoleLogonSid, NULL, console, &size) &&
        CheckTokenMembership(token, console, &member) && member &&
        GetTokenInformation(token, TokenSessionId, &session, sizeof(session), &size) &&
        session && session != MAXDWORD && session == WTSGetActiveConsoleSessionId() &&
        GetTokenInformation(token, TokenIntegrityLevel, &level, sizeof(level), &size) &&
        *GetSidSubAuthority(level.label.Label.Sid, 0) >= SECURITY_MANDATORY_MEDIUM_RID)
        *(DWORD *)result = session;
    CloseHandle(token);
}

void openClient(WDFDEVICE device, WDFREQUEST request, WDFFILEOBJECT file)
{
    DEVICE *d = context(device);
    DWORD session = 0;
    DWORD pid = WdfRequestGetRequestorProcessId(request);
    NTSTATUS status = WdfRequestImpersonate(request, SecurityIdentification, checkToken, &session);

    // File opens can run concurrently, outside the sequential control queue.
    AcquireSRWLockExclusive(&d->lock);
    if (!NT_SUCCESS(status) || !session || !pid)
        status = STATUS_ACCESS_DENIED;
    else if (d->owner)
        status = STATUS_SHARING_VIOLATION;
    else if (!d->hid)
        status = STATUS_DEVICE_NOT_READY;
    else {
        release(d);
        if (d->keys || d->buttons)
            status = STATUS_DEVICE_NOT_READY;
        else {
            d->owner = file;
            d->pid = pid;
            d->session = session;
            d->ready = FALSE;
        }
    }
    ReleaseSRWLockExclusive(&d->lock);
    WdfRequestComplete(request, status);
}

void closeClient(WDFFILEOBJECT file)
{
    DEVICE *d = context(WdfFileObjectGetDevice(file));
    AcquireSRWLockExclusive(&d->lock);
    if (file == d->owner) {
        d->owner = NULL;
        if (d->hid) release(d);
    }
    ReleaseSRWLockExclusive(&d->lock);
}

void reject(WDFQUEUE queue, WDFREQUEST request)
{
    UNREFERENCED_PARAMETER(queue);
    WdfRequestComplete(request, STATUS_INVALID_DEVICE_REQUEST);
}

void control(WDFQUEUE queue, WDFREQUEST request, size_t out, size_t in, ULONG code)
{
    DEVICE *d = context(WdfIoQueueGetDevice(queue));
    NTSTATUS status = STATUS_INVALID_PARAMETER;
    ULONG count = 0;
    AcquireSRWLockExclusive(&d->lock);
    if (!d->hid || !d->owner || WdfRequestGetFileObject(request) != d->owner ||
        WdfRequestGetRequestorProcessId(request) != d->pid) {
        status = STATUS_ACCESS_DENIED;
    } else if (d->session != WTSGetActiveConsoleSessionId()) {
        release(d);
        d->ready = FALSE;
        status = STATUS_ACCESS_DENIED;
    } else if (code == AI_VERSION && in == 0 && out == sizeof(ULONG)) {
        ULONG *version;
        status = WdfRequestRetrieveOutputBuffer(request, out, (PVOID *)&version, NULL);
        if (NT_SUCCESS(status)) {
            *version = 1;
            count = sizeof(*version);
            d->ready = TRUE;
        }
    } else if (code == AI_SEND_V1 && d->ready && (in == 8 || in == 9) && !out) {
        UCHAR *input, report[9];
        status = WdfRequestRetrieveInputBuffer(request, in, (PVOID *)&input, NULL);
        if (NT_SUCCESS(status)) {
            CopyMemory(report, input, in);
            status = validReport(report, in) ? submit(d, report, (ULONG)in) : STATUS_INVALID_PARAMETER;
        }
    }
    ReleaseSRWLockExclusive(&d->lock);
    WdfRequestCompleteWithInformation(request, status, count);
}
