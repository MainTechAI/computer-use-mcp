$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$WarningPreference = 'SilentlyContinue'

[Console]::InputEncoding = New-Object System.Text.UTF8Encoding($false)
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)

Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes

$nativeSource = @'
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Windows.Automation;
using System.Windows.Forms;

public static class T3ComputerUseNative
{
    // --- DPI Awareness ---
    private static readonly IntPtr DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 = new IntPtr(-4);
    private const int PROCESS_PER_MONITOR_DPI_AWARE = 2;
    private const int MDT_EFFECTIVE_DPI = 0;

    [DllImport("user32.dll", SetLastError = true)]
    private static extern bool SetProcessDpiAwarenessContext(IntPtr value);

    [DllImport("shcore.dll")]
    private static extern int SetProcessDpiAwareness(int awareness);

    [DllImport("user32.dll")]
    private static extern bool SetProcessDPIAware();

    [DllImport("shcore.dll")]
    private static extern int GetDpiForMonitor(IntPtr hmonitor, int dpiType, out uint dpiX, out uint dpiY);

    [DllImport("user32.dll")]
    private static extern IntPtr MonitorFromPoint(POINT pt, uint dwFlags);

    // --- System Metrics ---
    private const int SM_XVIRTUALSCREEN = 76;
    private const int SM_YVIRTUALSCREEN = 77;
    private const int SM_CXVIRTUALSCREEN = 78;
    private const int SM_CYVIRTUALSCREEN = 79;

    [DllImport("user32.dll")]
    private static extern int GetSystemMetrics(int nIndex);

    [DllImport("user32.dll")]
    private static extern IntPtr WindowFromPoint(POINT point);
    [DllImport("user32.dll")]
    private static extern IntPtr GetAncestor(IntPtr hwnd, uint flags);
    public static string WindowAtPoint(int x, int y)
    {
        var hit = WindowFromPoint(new POINT { X = x, Y = y });
        return GetAncestor(hit, 2 /* GA_ROOT */).ToInt64().ToString();
    }

    // --- Cursor & Input ---
    [StructLayout(LayoutKind.Sequential)]
    public struct POINT
    {
        public int X;
        public int Y;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct RECT
    {
        public int Left;
        public int Top;
        public int Right;
        public int Bottom;
    }

    [DllImport("user32.dll")]
    private static extern bool GetCursorPos(out POINT lpPoint);

    [DllImport("user32.dll", SetLastError = true)]
    private static extern uint SendInput(uint nInputs, INPUT[] pInputs, int cbSize);

    [DllImport("user32.dll")]
    private static extern uint MapVirtualKeyW(uint uCode, uint uMapType);

    [DllImport("user32.dll")]
    private static extern short VkKeyScanW(char ch);

    private const uint INPUT_MOUSE = 0;
    private const uint INPUT_KEYBOARD = 1;

    private const uint MOUSEEVENTF_MOVE = 0x0001;
    private const uint MOUSEEVENTF_LEFTDOWN = 0x0002;
    private const uint MOUSEEVENTF_LEFTUP = 0x0004;
    private const uint MOUSEEVENTF_RIGHTDOWN = 0x0008;
    private const uint MOUSEEVENTF_RIGHTUP = 0x0010;
    private const uint MOUSEEVENTF_MIDDLEDOWN = 0x0020;
    private const uint MOUSEEVENTF_MIDDLEUP = 0x0040;
    private const uint MOUSEEVENTF_WHEEL = 0x0800;
    private const uint MOUSEEVENTF_HWHEEL = 0x1000;
    private const uint MOUSEEVENTF_VIRTUALDESK = 0x4000;
    private const uint MOUSEEVENTF_ABSOLUTE = 0x8000;

    private const uint KEYEVENTF_EXTENDEDKEY = 0x0001;
    private const uint KEYEVENTF_KEYUP = 0x0002;
    private const uint KEYEVENTF_UNICODE = 0x0004;

    [StructLayout(LayoutKind.Sequential)]
    private struct INPUT
    {
        public uint type;
        public INPUTUNION u;
    }

    [StructLayout(LayoutKind.Explicit)]
    private struct INPUTUNION
    {
        [FieldOffset(0)] public MOUSEINPUT mi;
        [FieldOffset(0)] public KEYBDINPUT ki;
        [FieldOffset(0)] public HARDWAREINPUT hi;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct MOUSEINPUT
    {
        public int dx;
        public int dy;
        public uint mouseData;
        public uint dwFlags;
        public uint time;
        public IntPtr dwExtraInfo;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct KEYBDINPUT
    {
        public ushort wVk;
        public ushort wScan;
        public uint dwFlags;
        public uint time;
        public IntPtr dwExtraInfo;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct HARDWAREINPUT
    {
        public uint uMsg;
        public ushort wParamL;
        public ushort wParamH;
    }

    // --- Windows & DWM ---
    private delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

    [DllImport("user32.dll")]
    private static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);

    [DllImport("user32.dll")]
    private static extern bool IsWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    private static extern bool IsWindowVisible(IntPtr hWnd);

    [DllImport("user32.dll")]
    private static extern bool IsIconic(IntPtr hWnd);

    [DllImport("user32.dll")]
    private static extern IntPtr GetForegroundWindow();

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetWindowTextW(IntPtr hWnd, StringBuilder lpString, int nMaxCount);

    [DllImport("user32.dll")]
    private static extern int GetWindowTextLengthW(IntPtr hWnd);

    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);

    [DllImport("user32.dll")]
    private static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);

    [DllImport("user32.dll")]
    private static extern int GetWindowLongW(IntPtr hWnd, int nIndex);

    [DllImport("user32.dll")]
    private static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);

    [DllImport("user32.dll")]
    private static extern bool SetForegroundWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    private static extern bool BringWindowToTop(IntPtr hWnd);

    [DllImport("user32.dll")]
    private static extern bool AttachThreadInput(uint idAttach, uint idAttachTo, bool fAttach);

    [DllImport("kernel32.dll")]
    private static extern uint GetCurrentThreadId();

    [DllImport("user32.dll")]
    private static extern bool MoveWindow(IntPtr hWnd, int X, int Y, int nWidth, int nHeight, bool bRepaint);

    [DllImport("user32.dll")]
    private static extern bool PostMessageW(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);

    [DllImport("dwmapi.dll")]
    private static extern int DwmGetWindowAttribute(IntPtr hwnd, int dwAttribute, out int pvAttribute, int cbAttribute);

    [DllImport("dwmapi.dll")]
    private static extern int DwmGetWindowAttribute(IntPtr hwnd, int dwAttribute, out RECT pvAttribute, int cbAttribute);

    private const int GWL_EXSTYLE = -20;
    private const int WS_EX_TOOLWINDOW = 0x00000080;
    private const int DWMWA_EXTENDED_FRAME_BOUNDS = 9;
    private const int DWMWA_CLOAKED = 14;
    private const int SW_MINIMIZE = 6;
    private const int SW_MAXIMIZE = 3;
    private const int SW_RESTORE = 9;
    private const uint WM_CLOSE = 0x0010;

    public static bool DpiAware { get; private set; }

    public static void InitDpiAwareness()
    {
        try
        {
            if (SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2))
            {
                DpiAware = true;
                return;
            }
        }
        catch { }

        try
        {
            int hr = SetProcessDpiAwareness(PROCESS_PER_MONITOR_DPI_AWARE);
            if (hr == 0 || hr == unchecked((int)0x80070005))
            {
                DpiAware = true;
                return;
            }
        }
        catch { }

        try
        {
            DpiAware = SetProcessDPIAware();
        }
        catch
        {
            DpiAware = false;
        }
    }

    public static Dictionary<string, object> GetVirtualBounds()
    {
        int x = GetSystemMetrics(SM_XVIRTUALSCREEN);
        int y = GetSystemMetrics(SM_YVIRTUALSCREEN);
        int w = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        int h = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        if (w <= 0 || h <= 0)
        {
            var b = Screen.PrimaryScreen.Bounds;
            x = b.X; y = b.Y; w = b.Width; h = b.Height;
        }
        return new Dictionary<string, object>
        {
            { "x", x },
            { "y", y },
            { "width", w },
            { "height", h }
        };
    }

    public static Dictionary<string, object> GetCursor()
    {
        POINT pt;
        GetCursorPos(out pt);
        return new Dictionary<string, object> { { "x", pt.X }, { "y", pt.Y } };
    }

    public static List<Dictionary<string, object>> GetDisplays()
    {
        var list = new List<Dictionary<string, object>>();
        var screens = Screen.AllScreens;
        for (int i = 0; i < screens.Length; i++)
        {
            var s = screens[i];
            double scale = 1.0;
            try
            {
                POINT center = new POINT
                {
                    X = s.Bounds.X + s.Bounds.Width / 2,
                    Y = s.Bounds.Y + s.Bounds.Height / 2
                };
                IntPtr hMon = MonitorFromPoint(center, 2);
                uint dpiX, dpiY;
                if (hMon != IntPtr.Zero && GetDpiForMonitor(hMon, MDT_EFFECTIVE_DPI, out dpiX, out dpiY) == 0 && dpiX > 0)
                {
                    scale = Math.Round(dpiX / 96.0, 2);
                }
            }
            catch { }

            list.Add(new Dictionary<string, object>
            {
                { "index", i },
                { "id", s.DeviceName },
                { "name", s.DeviceName },
                { "primary", s.Primary },
                { "bounds", new Dictionary<string, object>
                    {
                        { "x", s.Bounds.X },
                        { "y", s.Bounds.Y },
                        { "width", s.Bounds.Width },
                        { "height", s.Bounds.Height }
                    }
                },
                { "workArea", new Dictionary<string, object>
                    {
                        { "x", s.WorkingArea.X },
                        { "y", s.WorkingArea.Y },
                        { "width", s.WorkingArea.Width },
                        { "height", s.WorkingArea.Height }
                    }
                },
                { "scaleFactor", scale }
            });
        }
        return list;
    }

    private static RECT GetAccurateWindowRect(IntPtr hWnd)
    {
        RECT r;
        try
        {
            if (DwmGetWindowAttribute(hWnd, DWMWA_EXTENDED_FRAME_BOUNDS, out r, Marshal.SizeOf(typeof(RECT))) == 0)
            {
                if (r.Right > r.Left && r.Bottom > r.Top)
                {
                    return r;
                }
            }
        }
        catch { }

        GetWindowRect(hWnd, out r);
        return r;
    }

    private static Dictionary<string, object> BuildWindowInfo(IntPtr hWnd, IntPtr foreground)
    {
        if (hWnd == IntPtr.Zero || !IsWindow(hWnd)) return null;

        int len = GetWindowTextLengthW(hWnd);
        var sb = new StringBuilder(len + 1);
        if (len > 0) GetWindowTextW(hWnd, sb, sb.Capacity);
        string title = sb.ToString();

        uint pid;
        GetWindowThreadProcessId(hWnd, out pid);
        string procName = "";
        try
        {
            using (var p = Process.GetProcessById((int)pid))
            {
                procName = p.ProcessName;
            }
        }
        catch { }

        RECT r = GetAccurateWindowRect(hWnd);
        return new Dictionary<string, object>
        {
            { "id", hWnd.ToInt64().ToString() },
            { "pid", (int)pid },
            { "processName", procName },
            { "title", title },
            { "bounds", new Dictionary<string, object>
                {
                    { "x", r.Left },
                    { "y", r.Top },
                    { "width", Math.Max(0, r.Right - r.Left) },
                    { "height", Math.Max(0, r.Bottom - r.Top) }
                }
            },
            { "isMinimized", IsIconic(hWnd) },
            { "isFocused", (hWnd == foreground) }
        };
    }

    public static Dictionary<string, object> GetActiveWindow()
    {
        IntPtr fg = GetForegroundWindow();
        if (fg == IntPtr.Zero) return null;
        return BuildWindowInfo(fg, fg);
    }

    public static List<Dictionary<string, object>> ListWindows()
    {
        var result = new List<Dictionary<string, object>>();
        IntPtr fg = GetForegroundWindow();
        EnumWindows((hWnd, lParam) =>
        {
            if (!IsWindowVisible(hWnd)) return true;

            int exStyle = GetWindowLongW(hWnd, GWL_EXSTYLE);
            if ((exStyle & WS_EX_TOOLWINDOW) != 0) return true;

            int cloaked = 0;
            try
            {
                if (DwmGetWindowAttribute(hWnd, DWMWA_CLOAKED, out cloaked, sizeof(int)) == 0 && cloaked != 0)
                {
                    return true;
                }
            }
            catch { }

            int len = GetWindowTextLengthW(hWnd);
            if (len <= 0) return true;

            var info = BuildWindowInfo(hWnd, fg);
            if (info == null) return true;
            var bounds = (Dictionary<string, object>)info["bounds"];
            if ((int)bounds["width"] <= 1 && (int)bounds["height"] <= 1 && !(bool)info["isMinimized"])
            {
                return true;
            }
            result.Add(info);
            return true;
        }, IntPtr.Zero);
        return result;
    }

    private static IntPtr ParseHwnd(string id)
    {
        long val;
        if (!long.TryParse(id, out val) || val == 0)
        {
            throw new ArgumentException("Invalid window id: " + id);
        }
        IntPtr hWnd = new IntPtr(val);
        if (!IsWindow(hWnd))
        {
            throw new InvalidOperationException("Window no longer exists: " + id);
        }
        return hWnd;
    }

    public static Dictionary<string, object> FocusWindow(string id)
    {
        IntPtr hWnd = ParseHwnd(id);
        if (IsIconic(hWnd))
        {
            ShowWindow(hWnd, SW_RESTORE);
        }
        IntPtr fg = GetForegroundWindow();
        uint dummy;
        uint fgThread = fg != IntPtr.Zero ? GetWindowThreadProcessId(fg, out dummy) : 0;
        uint curThread = GetCurrentThreadId();
        uint targetThread = GetWindowThreadProcessId(hWnd, out dummy);

        bool attachedFg = false;
        bool attachedTarget = false;
        try
        {
            if (fgThread != 0 && fgThread != curThread)
                attachedFg = AttachThreadInput(curThread, fgThread, true);
            if (targetThread != 0 && targetThread != curThread)
                attachedTarget = AttachThreadInput(curThread, targetThread, true);

            BringWindowToTop(hWnd);
            SetForegroundWindow(hWnd);
        }
        finally
        {
            if (attachedTarget) AttachThreadInput(curThread, targetThread, false);
            if (attachedFg) AttachThreadInput(curThread, fgThread, false);
        }

        Thread.Sleep(40);
        return BuildWindowInfo(hWnd, GetForegroundWindow());
    }

    public static void MinimizeWindow(string id) { ShowWindow(ParseHwnd(id), SW_MINIMIZE); }
    public static void MaximizeWindow(string id) { ShowWindow(ParseHwnd(id), SW_MAXIMIZE); }
    public static void RestoreWindow(string id) { ShowWindow(ParseHwnd(id), SW_RESTORE); }
    public static void CloseWindow(string id) { PostMessageW(ParseHwnd(id), WM_CLOSE, IntPtr.Zero, IntPtr.Zero); }

    public static void ResizeWindow(string id, int? x, int? y, int? width, int? height)
    {
        IntPtr hWnd = ParseHwnd(id);
        RECT cur;
        GetWindowRect(hWnd, out cur);
        int nx = x ?? cur.Left;
        int ny = y ?? cur.Top;
        int nw = width ?? (cur.Right - cur.Left);
        int nh = height ?? (cur.Bottom - cur.Top);
        MoveWindow(hWnd, nx, ny, Math.Max(50, nw), Math.Max(50, nh), true);
    }

    public static Dictionary<string, object> LaunchApp(string target, string[] args)
    {
        var psi = new ProcessStartInfo
        {
            FileName = target,
            UseShellExecute = true
        };
        if (args != null && args.Length > 0)
        {
            psi.Arguments = string.Join(" ", args.Select(a => a.Contains(" ") ? "\"" + a.Replace("\"", "\\\"") + "\"" : a));
        }
        var proc = Process.Start(psi);
        return new Dictionary<string, object>
        {
            { "pid", proc != null ? (object)proc.Id : null },
            { "target", target }
        };
    }

    // --- Mouse Helpers ---
    private static void SendMouseAbsoluteMove(int x, int y)
    {
        int vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        int vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        int vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        int vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        if (vw <= 1) vw = Screen.PrimaryScreen.Bounds.Width;
        if (vh <= 1) vh = Screen.PrimaryScreen.Bounds.Height;

        int normX = (int)Math.Round(((double)(x - vx) * 65535.0) / Math.Max(1, vw - 1));
        int normY = (int)Math.Round(((double)(y - vy) * 65535.0) / Math.Max(1, vh - 1));
        normX = Math.Max(0, Math.Min(65535, normX));
        normY = Math.Max(0, Math.Min(65535, normY));

        var input = new INPUT
        {
            type = INPUT_MOUSE,
            u = new INPUTUNION
            {
                mi = new MOUSEINPUT
                {
                    dx = normX,
                    dy = normY,
                    mouseData = 0,
                    dwFlags = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                    time = 0,
                    dwExtraInfo = IntPtr.Zero
                }
            }
        };
        SendInput(1, new[] { input }, Marshal.SizeOf(typeof(INPUT)));
    }

    private static void SendMouseFlags(uint flags, uint mouseData = 0)
    {
        var input = new INPUT
        {
            type = INPUT_MOUSE,
            u = new INPUTUNION
            {
                mi = new MOUSEINPUT
                {
                    dx = 0,
                    dy = 0,
                    mouseData = mouseData,
                    dwFlags = flags,
                    time = 0,
                    dwExtraInfo = IntPtr.Zero
                }
            }
        };
        SendInput(1, new[] { input }, Marshal.SizeOf(typeof(INPUT)));
    }

    private static uint ButtonDownFlag(string button)
    {
        switch ((button ?? "left").ToLowerInvariant())
        {
            case "right": return MOUSEEVENTF_RIGHTDOWN;
            case "middle": return MOUSEEVENTF_MIDDLEDOWN;
            default: return MOUSEEVENTF_LEFTDOWN;
        }
    }

    private static uint ButtonUpFlag(string button)
    {
        switch ((button ?? "left").ToLowerInvariant())
        {
            case "right": return MOUSEEVENTF_RIGHTUP;
            case "middle": return MOUSEEVENTF_MIDDLEUP;
            default: return MOUSEEVENTF_LEFTUP;
        }
    }

    public static Dictionary<string, object> MouseMove(int x, int y, bool smooth, int durationMs)
    {
        if (smooth && durationMs > 0)
        {
            POINT start;
            GetCursorPos(out start);
            int steps = Math.Max(5, Math.Min(60, durationMs / 10));
            int stepDelay = Math.Max(1, durationMs / steps);
            for (int i = 1; i <= steps; i++)
            {
                double t = (double)i / steps;
                // Smoothstep easing
                double eased = t * t * (3.0 - 2.0 * t);
                int cx = (int)Math.Round(start.X + (x - start.X) * eased);
                int cy = (int)Math.Round(start.Y + (y - start.Y) * eased);
                SendMouseAbsoluteMove(cx, cy);
                Thread.Sleep(stepDelay);
            }
        }
        else
        {
            SendMouseAbsoluteMove(x, y);
        }
        return GetCursor();
    }

    public static Dictionary<string, object> MouseDown(string button, int? x, int? y)
    {
        if (x.HasValue && y.HasValue)
        {
            SendMouseAbsoluteMove(x.Value, y.Value);
            Thread.Sleep(10);
        }
        SendMouseFlags(ButtonDownFlag(button));
        return GetCursor();
    }

    public static Dictionary<string, object> MouseUp(string button, int? x, int? y)
    {
        if (x.HasValue && y.HasValue)
        {
            SendMouseAbsoluteMove(x.Value, y.Value);
            Thread.Sleep(10);
        }
        SendMouseFlags(ButtonUpFlag(button));
        return GetCursor();
    }

    public static Dictionary<string, object> MouseClick(int? x, int? y, string button, int clickCount, string[] modifiers, int holdMs)
    {
        if (x.HasValue && y.HasValue)
        {
            SendMouseAbsoluteMove(x.Value, y.Value);
            Thread.Sleep(15);
        }

        var mods = modifiers ?? new string[0];
        foreach (var m in mods) KeyDown(m);
        if (mods.Length > 0) Thread.Sleep(15);

        try
        {
            uint down = ButtonDownFlag(button);
            uint up = ButtonUpFlag(button);
            int count = Math.Max(1, Math.Min(5, clickCount));
            for (int i = 0; i < count; i++)
            {
                SendMouseFlags(down);
                if (holdMs > 0) Thread.Sleep(holdMs);
                else Thread.Sleep(15);
                SendMouseFlags(up);
                if (i < count - 1) Thread.Sleep(45);
            }
        }
        finally
        {
            if (mods.Length > 0) Thread.Sleep(15);
            for (int i = mods.Length - 1; i >= 0; i--) KeyUp(mods[i]);
        }
        return GetCursor();
    }

    public static Dictionary<string, object> MouseDrag(int fromX, int fromY, int toX, int toY, string button, int durationMs, int steps)
    {
        SendMouseAbsoluteMove(fromX, fromY);
        Thread.Sleep(25);
        SendMouseFlags(ButtonDownFlag(button));
        Thread.Sleep(35);

        int count = Math.Max(4, Math.Min(100, steps > 0 ? steps : Math.Max(10, durationMs / 15)));
        int delay = Math.Max(2, durationMs / count);
        for (int i = 1; i <= count; i++)
        {
            double t = (double)i / count;
            int cx = (int)Math.Round(fromX + (toX - fromX) * t);
            int cy = (int)Math.Round(fromY + (toY - fromY) * t);
            SendMouseAbsoluteMove(cx, cy);
            Thread.Sleep(delay);
        }

        Thread.Sleep(35);
        SendMouseFlags(ButtonUpFlag(button));
        return GetCursor();
    }

    public static Dictionary<string, object> MouseScroll(int? x, int? y, int deltaX, int deltaY)
    {
        if (x.HasValue && y.HasValue)
        {
            SendMouseAbsoluteMove(x.Value, y.Value);
            Thread.Sleep(15);
        }
        if (deltaY != 0)
        {
            // Standard web/computer-use convention: positive deltaY scrolls DOWN.
            // Win32 WHEEL_DELTA: negative scrolls DOWN, positive scrolls UP.
            int wheelAmount = -deltaY;
            SendMouseFlags(MOUSEEVENTF_WHEEL, unchecked((uint)wheelAmount));
        }
        if (deltaX != 0)
        {
            SendMouseFlags(MOUSEEVENTF_HWHEEL, unchecked((uint)deltaX));
        }
        return GetCursor();
    }

    // --- Keyboard Helpers ---
    private static readonly Dictionary<string, ushort> NamedKeys = new Dictionary<string, ushort>(StringComparer.OrdinalIgnoreCase)
    {
        { "ctrl", 0x11 }, { "control", 0x11 }, { "lctrl", 0xA2 }, { "rctrl", 0xA3 },
        { "shift", 0x10 }, { "lshift", 0xA0 }, { "rshift", 0xA1 },
        { "alt", 0x12 }, { "lalt", 0xA4 }, { "ralt", 0xA5 },
        { "meta", 0x5B }, { "win", 0x5B }, { "lwin", 0x5B }, { "rwin", 0x5C }, { "cmd", 0x5B },
        { "enter", 0x0D }, { "return", 0x0D },
        { "escape", 0x1B }, { "esc", 0x1B },
        { "tab", 0x09 },
        { "space", 0x20 },
        { "backspace", 0x08 },
        { "delete", 0x2E },
        { "insert", 0x2D },
        { "home", 0x24 },
        { "end", 0x23 },
        { "pageup", 0x21 },
        { "pagedown", 0x22 },
        { "arrowup", 0x26 }, { "up", 0x26 },
        { "arrowdown", 0x28 }, { "down", 0x28 },
        { "arrowleft", 0x25 }, { "left", 0x25 },
        { "arrowright", 0x27 }, { "right", 0x27 },
        { "capslock", 0x14 },
        { "numlock", 0x90 },
        { "scrolllock", 0x91 },
        { "printscreen", 0x2C },
        { "pause", 0x13 },
        { "contextmenu", 0x5D },
        { "volumemute", 0xAD },
        { "volumedown", 0xAE },
        { "volumeup", 0xAF },
        { "medianexttrack", 0xB0 },
        { "mediaprevtrack", 0xB1 },
        { "mediaplaypause", 0xB3 },
        { "f1", 0x70 }, { "f2", 0x71 }, { "f3", 0x72 }, { "f4", 0x73 },
        { "f5", 0x74 }, { "f6", 0x75 }, { "f7", 0x76 }, { "f8", 0x77 },
        { "f9", 0x78 }, { "f10", 0x79 }, { "f11", 0x7A }, { "f12", 0x7B },
        { "f13", 0x7C }, { "f14", 0x7D }, { "f15", 0x7E }, { "f16", 0x7F },
        { "f17", 0x80 }, { "f18", 0x81 }, { "f19", 0x82 }, { "f20", 0x83 },
        { "f21", 0x84 }, { "f22", 0x85 }, { "f23", 0x86 }, { "f24", 0x87 }
    };

    private static readonly HashSet<ushort> ExtendedVks = new HashSet<ushort>
    {
        0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, // PageUp/Down, End, Home, Arrows
        0x2C, 0x2D, 0x2E,                               // PrintScreen, Insert, Delete
        0x5B, 0x5C, 0x5D,                               // LWin, RWin, Apps
        0xA3, 0xA5,                                     // RCtrl, RAlt
        0x90                                            // NumLock
    };

    private static ushort ResolveVirtualKey(string key, out bool needsShift)
    {
        needsShift = false;
        ushort vk;
        if (NamedKeys.TryGetValue(key, out vk))
        {
            return vk;
        }
        if (key.Length == 1)
        {
            char c = key[0];
            if (c >= 'a' && c <= 'z') return (ushort)(c - 'a' + 0x41);
            if (c >= 'A' && c <= 'Z') return (ushort)(c - 'A' + 0x41);
            if (c >= '0' && c <= '9') return (ushort)c;

            short scanned = VkKeyScanW(c);
            if (scanned != -1)
            {
                needsShift = ((scanned >> 8) & 1) != 0;
                return (ushort)(scanned & 0xFF);
            }
        }
        throw new ArgumentException("Unsupported key name: " + key);
    }

    private static void SendVk(ushort vk, bool keyUp)
    {
        uint flags = 0;
        if (ExtendedVks.Contains(vk)) flags |= KEYEVENTF_EXTENDEDKEY;
        if (keyUp) flags |= KEYEVENTF_KEYUP;
        ushort scan = (ushort)MapVirtualKeyW(vk, 0);

        var input = new INPUT
        {
            type = INPUT_KEYBOARD,
            u = new INPUTUNION
            {
                ki = new KEYBDINPUT
                {
                    wVk = vk,
                    wScan = scan,
                    dwFlags = flags,
                    time = 0,
                    dwExtraInfo = IntPtr.Zero
                }
            }
        };
        SendInput(1, new[] { input }, Marshal.SizeOf(typeof(INPUT)));
    }

    public static void KeyDown(string key)
    {
        bool needsShift;
        ushort vk = ResolveVirtualKey(key, out needsShift);
        SendVk(vk, false);
    }

    public static void KeyUp(string key)
    {
        bool needsShift;
        ushort vk = ResolveVirtualKey(key, out needsShift);
        SendVk(vk, true);
    }

    public static void KeyPress(string key, string[] modifiers, int repeat, int delayMs)
    {
        var mods = modifiers ?? new string[0];
        bool needsShift;
        ushort vk = ResolveVirtualKey(key, out needsShift);

        var activeMods = new List<string>(mods);
        if (needsShift && !activeMods.Any(m => m.Equals("shift", StringComparison.OrdinalIgnoreCase)))
        {
            activeMods.Add("shift");
        }

        foreach (var m in activeMods) KeyDown(m);
        if (activeMods.Count > 0) Thread.Sleep(12);

        try
        {
            int count = Math.Max(1, Math.Min(100, repeat));
            for (int i = 0; i < count; i++)
            {
                SendVk(vk, false);
                Thread.Sleep(12);
                SendVk(vk, true);
                if (i < count - 1) Thread.Sleep(Math.Max(15, delayMs));
            }
        }
        finally
        {
            if (activeMods.Count > 0) Thread.Sleep(12);
            for (int i = activeMods.Count - 1; i >= 0; i--) KeyUp(activeMods[i]);
        }
    }

    public static void KeyHold(string key, int durationMs)
    {
        KeyDown(key);
        try
        {
            Thread.Sleep(Math.Max(10, Math.Min(10000, durationMs)));
        }
        finally
        {
            KeyUp(key);
        }
    }

    public static void TypeText(string text, int delayMs, bool pressEnter)
    {
        if (!string.IsNullOrEmpty(text))
        {
            int i = 0;
            while (i < text.Length)
            {
                char c = text[i];
                if (c == '\r' && i + 1 < text.Length && text[i + 1] == '\n')
                {
                    SendVk(0x0D, false);
                    SendVk(0x0D, true);
                    i += 2;
                }
                else if (c == '\n' || c == '\r')
                {
                    SendVk(0x0D, false);
                    SendVk(0x0D, true);
                    i++;
                }
                else if (c == '\t')
                {
                    SendVk(0x09, false);
                    SendVk(0x09, true);
                    i++;
                }
                else
                {
                    var inputs = new INPUT[2];
                    inputs[0] = new INPUT
                    {
                        type = INPUT_KEYBOARD,
                        u = new INPUTUNION
                        {
                            ki = new KEYBDINPUT
                            {
                                wVk = 0,
                                wScan = (ushort)c,
                                dwFlags = KEYEVENTF_UNICODE,
                                time = 0,
                                dwExtraInfo = IntPtr.Zero
                            }
                        }
                    };
                    inputs[1] = new INPUT
                    {
                        type = INPUT_KEYBOARD,
                        u = new INPUTUNION
                        {
                            ki = new KEYBDINPUT
                            {
                                wVk = 0,
                                wScan = (ushort)c,
                                dwFlags = KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                                time = 0,
                                dwExtraInfo = IntPtr.Zero
                            }
                        }
                    };
                    SendInput(2, inputs, Marshal.SizeOf(typeof(INPUT)));
                    i++;
                }

                if (delayMs > 0) Thread.Sleep(delayMs);
            }
        }

        if (pressEnter)
        {
            Thread.Sleep(15);
            SendVk(0x0D, false);
            Thread.Sleep(12);
            SendVk(0x0D, true);
        }
    }

    // --- Screenshot ---
    private static ImageCodecInfo GetEncoder(ImageFormat format)
    {
        return ImageCodecInfo.GetImageDecoders().FirstOrDefault(c => c.FormatID == format.Guid);
    }

    private static void DrawCursorMarker(Graphics g, float cx, float cy)
    {
        g.SmoothingMode = SmoothingMode.AntiAlias;
        const float outerR = 11f;
        const float innerR = 4f;
        const float cross = 16f;

        using (var shadowPen = new Pen(Color.FromArgb(210, 0, 0, 0), 3.5f))
        using (var brightPen = new Pen(Color.FromArgb(245, 255, 59, 48), 1.8f))
        using (var centerBrush = new SolidBrush(Color.FromArgb(255, 255, 230, 0)))
        {
            g.DrawLine(shadowPen, cx - cross, cy, cx - innerR, cy);
            g.DrawLine(shadowPen, cx + innerR, cy, cx + cross, cy);
            g.DrawLine(shadowPen, cx, cy - cross, cx, cy - innerR);
            g.DrawLine(shadowPen, cx, cy + innerR, cx, cy + cross);
            g.DrawEllipse(shadowPen, cx - outerR, cy - outerR, outerR * 2, outerR * 2);

            g.DrawLine(brightPen, cx - cross, cy, cx - innerR, cy);
            g.DrawLine(brightPen, cx + innerR, cy, cx + cross, cy);
            g.DrawLine(brightPen, cx, cy - cross, cx, cy - innerR);
            g.DrawLine(brightPen, cx, cy + innerR, cx, cy + cross);
            g.DrawEllipse(brightPen, cx - outerR, cy - outerR, outerR * 2, outerR * 2);

            g.FillEllipse(centerBrush, cx - 2.2f, cy - 2.2f, 4.4f, 4.4f);
        }
    }

    public static Dictionary<string, object> CaptureScreenshot(
        int originX, int originY, int width, int height,
        int maxWidth, int maxHeight,
        string format, int quality, bool showCursor,
        object displayIndex, string label)
    {
        if (width <= 0 || height <= 0)
            throw new ArgumentException("Invalid capture size: " + width + "x" + height);

        double ratio = 1.0;
        if (maxWidth > 0 && width > maxWidth) ratio = Math.Min(ratio, (double)maxWidth / width);
        if (maxHeight > 0 && height > maxHeight) ratio = Math.Min(ratio, (double)maxHeight / height);

        int outW = Math.Max(1, (int)Math.Round(width * ratio));
        int outH = Math.Max(1, (int)Math.Round(height * ratio));
        double scaleX = (double)width / outW;
        double scaleY = (double)height / outH;

        POINT cursor;
        GetCursorPos(out cursor);

        byte[] bytes;
        string mimeType;

        using (var rawBmp = new Bitmap(width, height, PixelFormat.Format24bppRgb))
        {
            using (var rawG = Graphics.FromImage(rawBmp))
            {
                rawG.CopyFromScreen(originX, originY, 0, 0, new Size(width, height), CopyPixelOperation.SourceCopy);
            }

            Bitmap targetBmp = rawBmp;
            bool ownsTarget = false;
            if (outW != width || outH != height)
            {
                targetBmp = new Bitmap(outW, outH, PixelFormat.Format24bppRgb);
                ownsTarget = true;
                using (var g = Graphics.FromImage(targetBmp))
                {
                    g.CompositingQuality = CompositingQuality.HighQuality;
                    g.InterpolationMode = InterpolationMode.HighQualityBicubic;
                    g.SmoothingMode = SmoothingMode.HighQuality;
                    g.PixelOffsetMode = PixelOffsetMode.HighQuality;
                    g.DrawImage(rawBmp, 0, 0, outW, outH);
                }
            }

            try
            {
                if (showCursor && cursor.X >= originX && cursor.X < originX + width && cursor.Y >= originY && cursor.Y < originY + height)
                {
                    float cx = (float)((cursor.X - originX) / scaleX);
                    float cy = (float)((cursor.Y - originY) / scaleY);
                    using (var g = Graphics.FromImage(targetBmp))
                    {
                        DrawCursorMarker(g, cx, cy);
                    }
                }

                using (var ms = new MemoryStream())
                {
                    bool isPng = string.Equals(format, "png", StringComparison.OrdinalIgnoreCase);
                    if (isPng)
                    {
                        targetBmp.Save(ms, ImageFormat.Png);
                        mimeType = "image/png";
                    }
                    else
                    {
                        var jpegEncoder = GetEncoder(ImageFormat.Jpeg);
                        var ep = new EncoderParameters(1);
                        int q = Math.Max(10, Math.Min(100, quality > 0 ? quality : 85));
                        ep.Param[0] = new EncoderParameter(System.Drawing.Imaging.Encoder.Quality, (long)q);
                        targetBmp.Save(ms, jpegEncoder, ep);
                        mimeType = "image/jpeg";
                    }
                    bytes = ms.ToArray();
                }
            }
            finally
            {
                if (ownsTarget) targetBmp.Dispose();
            }
        }

        return new Dictionary<string, object>
        {
            { "base64", Convert.ToBase64String(bytes) },
            { "mimeType", mimeType },
            { "cursor", new Dictionary<string, object> { { "x", cursor.X }, { "y", cursor.Y } } },
            { "activeWindow", GetActiveWindow() },
            { "mapping", new Dictionary<string, object>
                {
                    { "originX", originX },
                    { "originY", originY },
                    { "sourceWidth", width },
                    { "sourceHeight", height },
                    { "imageWidth", outW },
                    { "imageHeight", outH },
                    { "scaleX", scaleX },
                    { "scaleY", scaleY },
                    { "displayIndex", displayIndex },
                    { "label", label },
                    { "capturedAt", DateTimeOffset.UtcNow.ToUnixTimeMilliseconds() }
                }
            }
        };
    }

    // --- UI Automation Tree ---
    public static Dictionary<string, object> GetUiTree(
        string windowId, string query, string[] roles,
        int maxDepth, int maxElements, bool includeOffscreen, bool requireComplete)
    {
        IntPtr hWnd = !string.IsNullOrEmpty(windowId) ? ParseHwnd(windowId) : GetForegroundWindow();
        if (hWnd == IntPtr.Zero)
        {
            return new Dictionary<string, object>
            {
                { "window", null },
                { "elements", new List<object>() },
                { "truncated", false }
            };
        }

        var winInfo = BuildWindowInfo(hWnd, GetForegroundWindow());
        var root = AutomationElement.FromHandle(hWnd);
        var elements = new List<Dictionary<string, object>>();
        bool truncated = false;

        int depthLimit = Math.Max(1, Math.Min(15, maxDepth > 0 ? maxDepth : 6));
        int elemLimit = Math.Max(1, Math.Min(500, maxElements > 0 ? maxElements : 150));
        var roleSet = (roles != null && roles.Length > 0)
            ? new HashSet<string>(roles.Select(r => r.Trim().ToLowerInvariant()))
            : null;
        string qLower = string.IsNullOrWhiteSpace(query) ? null : query.Trim().ToLowerInvariant();

        var walker = TreeWalker.ControlViewWalker;
        var queue = new Queue<Tuple<AutomationElement, int>>();
        queue.Enqueue(Tuple.Create(root, 0));

        int nextRef = 1;
        int visited = 0;
        const int maxVisited = 2500;

        while (queue.Count > 0)
        {
            if (elements.Count >= elemLimit || visited >= maxVisited)
            {
                truncated = true;
                break;
            }

            var pair = queue.Dequeue();
            var el = pair.Item1;
            int depth = pair.Item2;
            visited++;

            try
            {
                var cur = el.Current;
                bool isOffscreen = cur.IsOffscreen;
                if (isOffscreen && !includeOffscreen && depth > 0)
                {
                    continue;
                }

                string controlType = cur.ControlType != null ? cur.ControlType.ProgrammaticName.Replace("ControlType.", "") : "Unknown";
                string name = cur.Name ?? "";
                string autoId = cur.AutomationId ?? "";
                bool isPassword = cur.IsPassword;
                bool isEnabled = cur.IsEnabled;

                var rect = cur.BoundingRectangle;
                bool hasRect = !rect.IsEmpty && !double.IsInfinity(rect.Width) && !double.IsInfinity(rect.Height) && rect.Width > 0 && rect.Height > 0;

                string val = null;
                string toggleState = null;
                bool valueTruncated = false;
                if (isPassword)
                {
                    val = "[REDACTED]";
                }
                else
                {
                    object patternObj;
                    if (el.TryGetCurrentPattern(ValuePattern.Pattern, out patternObj))
                    {
                        var vp = patternObj as ValuePattern;
                        if (vp != null)
                        {
                            string rawVal = vp.Current.Value;
                            valueTruncated = rawVal != null && rawVal.Length > 160;
                            val = valueTruncated ? rawVal.Substring(0, 160) + "..." : rawVal;
                        }
                    }
                    if (el.TryGetCurrentPattern(TogglePattern.Pattern, out patternObj))
                        toggleState = ((TogglePattern)patternObj).Current.ToggleState.ToString();
                }

                bool matchesRole = roleSet == null || roleSet.Contains(controlType.ToLowerInvariant());
                bool matchesQuery = qLower == null
                    || name.ToLowerInvariant().Contains(qLower)
                    || autoId.ToLowerInvariant().Contains(qLower)
                    || controlType.ToLowerInvariant().Contains(qLower)
                    || (val != null && !isPassword && val.ToLowerInvariant().Contains(qLower));

                bool isMeaningful = depth == 0
                    || !string.IsNullOrWhiteSpace(name)
                    || !string.IsNullOrWhiteSpace(autoId)
                    || !string.IsNullOrEmpty(val)
                    || controlType == "Button"
                    || controlType == "Edit"
                    || controlType == "ComboBox"
                    || controlType == "CheckBox"
                    || controlType == "RadioButton"
                    || controlType == "Hyperlink"
                    || controlType == "MenuItem"
                    || controlType == "TabItem"
                    || controlType == "ListItem"
                    || controlType == "TreeItem";

                if (hasRect && isMeaningful && matchesRole && matchesQuery)
                {
                    int bx = (int)Math.Round(rect.X);
                    int by = (int)Math.Round(rect.Y);
                    int bw = Math.Max(1, (int)Math.Round(rect.Width));
                    int bh = Math.Max(1, (int)Math.Round(rect.Height));
                    var node = new Dictionary<string, object>
                    {
                        { "ref", nextRef++ },
                        { "role", controlType },
                        { "name", name },
                        { "isEnabled", isEnabled },
                        { "isOffscreen", isOffscreen },
                        { "bounds", new Dictionary<string, object>
                            {
                                { "x", bx },
                                { "y", by },
                                { "width", bw },
                                { "height", bh }
                            }
                        },
                        { "center", new Dictionary<string, object>
                            {
                                { "x", bx + bw / 2 },
                                { "y", by + bh / 2 }
                            }
                        },
                        { "depth", depth }
                    };
                    if (!string.IsNullOrEmpty(autoId)) node["automationId"] = autoId;
                    if (val != null) node["value"] = val;
                    if (valueTruncated) node["valueTruncated"] = true;
                    if (toggleState != null) node["toggleState"] = toggleState;
                    if (isPassword) node["isPassword"] = true;
                    elements.Add(node);
                }

                if (depth < depthLimit || requireComplete)
                {
                    var child = walker.GetFirstChild(el);
                    while (child != null)
                    {
                        if (depth >= depthLimit || visited + queue.Count >= maxVisited) { truncated = true; break; }
                        queue.Enqueue(Tuple.Create(child, depth + 1));
                        child = walker.GetNextSibling(child);
                    }
                }
            }
            catch
            {
                // Incomplete traversal cannot prove that a control disappeared.
                if (requireComplete) truncated = true;
            }
        }

        return new Dictionary<string, object>
        {
            { "window", winInfo },
            { "elements", elements },
            { "truncated", truncated }
        };
    }

    // Keep actual UIA objects, never replay a tree index or screen coordinate.
    private static readonly Dictionary<string, Dictionary<string, AutomationElement>> inspections =
        new Dictionary<string, Dictionary<string, AutomationElement>>();
    private static readonly List<string> inspectionOrder = new List<string>();

    // On HWND-backed forms, UIA repeatedly re-discovers every native child even
    // when only the page or filter changed. Keep one short-lived list of direct
    // children. Re-read all properties, patterns and descendants on every scan.
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string cls, string name);

    private sealed class ChildIndex
    {
        public IntPtr Root;
        public int Pid;
        public int[] Handles;
        public AutomationElement[] Elements;
        public Stopwatch Age = Stopwatch.StartNew();
    }
    private static ChildIndex recentChildren;

    private static int[] NativeChildren(IntPtr hwnd)
    {
        var handles = new List<int>();
        var child = IntPtr.Zero;
        while ((child = FindWindowExW(hwnd, child, null, null)) != IntPtr.Zero)
        {
            if (handles.Count >= 2500) return null;
            handles.Add(unchecked((int)child.ToInt64()));
        }
        return handles.ToArray();
    }

    private static IEnumerable<AutomationElement> WalkChildren(AutomationElement parent, TreeWalker walker, CacheRequest cache)
    {
        for (var child = walker.GetFirstChild(parent, cache); child != null; child = walker.GetNextSibling(child, cache))
            yield return child;
    }

    private static IEnumerable<AutomationElement> DirectChildren(AutomationElement root, TreeWalker walker,
        CacheRequest cache, IntPtr hwnd, int pid)
    {
        var previous = recentChildren;
        recentChildren = null;
        var cls = root.Cached.ClassName ?? "";
        bool native = cls == "#32770" || cls.StartsWith("WindowsForms10.Window.", StringComparison.OrdinalIgnoreCase);
        var handles = native ? NativeChildren(hwnd) : null;
        if (handles == null || handles.Length < 32)
            return WalkChildren(root, walker, cache);
        if (previous != null && previous.Root == hwnd && previous.Pid == pid &&
            previous.Age.ElapsedMilliseconds < 15000 && previous.Handles.SequenceEqual(handles))
        {
            try
            {
                var refreshed = new List<AutomationElement>();
                foreach (var old in previous.Elements)
                {
                    var current = old.GetUpdatedCache(cache);
                    if (current.Cached.NativeWindowHandle != old.Cached.NativeWindowHandle ||
                        current.Cached.ProcessId != pid || current.Cached.ControlType != old.Cached.ControlType)
                        break;
                    refreshed.Add(current);
                }
                if (refreshed.Count == previous.Elements.Length && handles.SequenceEqual(NativeChildren(hwnd) ?? new int[0]))
                {
                    recentChildren = previous;
                    return refreshed;
                }
            }
            catch (ElementNotAvailableException) { }
            catch (InvalidOperationException) { }
            catch (COMException) { }
        }
        // Keep the 2,500-node limit, including the root and one lookahead for truncation.
        var children = WalkChildren(root, walker, cache).Take(2500).ToArray();
        // Virtualized lists and mixed native/virtual content always use the walker.
        if (children.Length < 2500 &&
            children.All(e => e.Cached.ProcessId == pid && !e.Cached.IsPassword &&
                (e.Cached.NativeWindowHandle != 0 || e.Cached.ControlType == ControlType.TitleBar)) &&
            children.Select(e => e.Cached.NativeWindowHandle).Where(h => h != 0).SequenceEqual(handles))
            recentChildren = new ChildIndex { Root = hwnd, Pid = pid, Handles = handles, Elements = children };
        return children;
    }

    // Batch metadata with traversal. Field contents and dispatch checks stay live.
    private static CacheRequest InspectionCache()
    {
        var request = new CacheRequest();
        request.TreeScope = TreeScope.Element;
        request.Add(AutomationElement.NativeWindowHandleProperty);
        request.Add(AutomationElement.ClassNameProperty);
        request.Add(AutomationElement.ProcessIdProperty);
        request.Add(AutomationElement.IsPasswordProperty);
        request.Add(AutomationElement.IsEnabledProperty);
        request.Add(AutomationElement.IsOffscreenProperty);
        request.Add(AutomationElement.ControlTypeProperty);
        request.Add(AutomationElement.NameProperty);
        request.Add(AutomationElement.AutomationIdProperty);
        request.Add(InvokePattern.Pattern);
        request.Add(TogglePattern.Pattern);
        request.Add(SelectionItemPattern.Pattern);
        request.Add(ValuePattern.Pattern);
        return request;
    }

    private static string ControlKey(AutomationElement el, bool cached, out string role)
    {
        var c = cached ? el.Cached : el.Current;
        // File Explorer can expose actionable elements without a UIA type.
        // Skip them during inspection and reject refs that lose their identity.
        var type = c.ControlType;
        var runtimeId = el.GetRuntimeId();
        if (type == null || runtimeId == null || runtimeId.Length == 0)
            throw new InvalidOperationException("Background control has no stable identity.");
        var automationId = c.AutomationId ?? "";
        role = type.ProgrammaticName.Replace("ControlType.", "");
        return string.Join(".", runtimeId) + ":" + type.Id + ":" +
            automationId.Length + ":" + automationId + ":" + c.Name;
    }

    private static bool CanUse(AutomationElement el, int pid)
    {
        var c = el.Current;
        return c.ProcessId == pid && c.IsEnabled && !c.IsOffscreen && !c.IsPassword;
    }

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr SendMessageTimeoutW(IntPtr hwnd, uint msg, IntPtr wParam,
        string lParam, uint flags, uint timeout, out IntPtr result);

    [DllImport("user32.dll")]
    private static extern bool IsChild(IntPtr parent, IntPtr child);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetClassNameW(IntPtr hwnd, StringBuilder name, int size);

    [DllImport("user32.dll", EntryPoint = "SendMessageTimeoutW")]
    private static extern IntPtr SendButtonMessage(IntPtr hwnd, uint msg, IntPtr wParam,
        IntPtr lParam, uint flags, uint timeout, out IntPtr result);

    [DllImport("oleacc.dll")]
    private static extern int AccessibleObjectFromWindow(IntPtr hwnd, uint objectId,
        ref Guid iid, [MarshalAs(UnmanagedType.Interface)] out Accessibility.IAccessible accessible);

    private static bool PressBackgroundButton(AutomationElement target, IntPtr root)
    {
        var child = new IntPtr(target.Current.NativeWindowHandle);
        if (!IsChild(root, child)) return false;
        var name = new StringBuilder(256);
        GetClassNameW(child, name, name.Capacity);
        var cls = name.ToString().ToLowerInvariant();
        if (cls != "button" && !cls.StartsWith("windowsforms10.button.")) return false;
        // BM_CLICK simulates a mouse down which can activate the window. Deliver
        // Space to this button's own window procedure instead of the input queue.
        IntPtr result;
        if (cls.StartsWith("windowsforms10.button."))
        {
            // Owner-drawn WinForms buttons implement their own MSAA action.
            Accessibility.IAccessible accessible;
            var iid = typeof(Accessibility.IAccessible).GUID;
            if (AccessibleObjectFromWindow(child, 0xfffffffc, ref iid, out accessible) != 0 || accessible == null)
                throw new InvalidOperationException("Button does not expose a background action.");
            accessible.accDoDefaultAction(0);
            return true;
        }
        var space = new IntPtr(0x20);
        if (SendButtonMessage(child, 0x100, space, new IntPtr(0x390001), 2, 2000, out result) == IntPtr.Zero ||
            SendButtonMessage(child, 0x101, space, new IntPtr(unchecked((int)0xc0390001)), 2, 2000, out result) == IntPtr.Zero)
            throw new InvalidOperationException("Button action timed out. Inspect before retrying.");
        return true;
    }

    private static bool IsItemContainerType(ControlType type)
    {
        return type == ControlType.ListItem || type == ControlType.TreeItem || type == ControlType.DataItem;
    }

    private static bool AllowsBackgroundSetValue(ControlType type, bool insideItem)
    {
        if (insideItem || type == null) return false;
        if (IsItemContainerType(type) || type == ControlType.ScrollBar) return false;
        return true;
    }

    private static bool HasItemContainerAncestor(AutomationElement target, IntPtr root, TreeWalker walker)
    {
        var rootEl = AutomationElement.FromHandle(root);
        var cur = target;
        for (int i = 0; i < 32 && cur != null; i++)
        {
            if (IsItemContainerType(cur.Current.ControlType)) return true;
            if (Automation.Compare(rootEl, cur)) break;
            cur = walker.GetParent(cur);
        }
        return false;
    }

    private static void SetBackgroundValue(AutomationElement target, IntPtr root, string text)
    {
        var c = target.Current;
        if (!AllowsBackgroundSetValue(c.ControlType, false) || HasItemContainerAncestor(target, root, TreeWalker.ControlViewWalker))
            throw new InvalidOperationException("Refusing setValue on list, tree, data item, or scrollbar controls to avoid unintended inline edits or file renames.");
        object pattern;
        if (!target.TryGetCurrentPattern(ValuePattern.Pattern, out pattern) || pattern == null)
            throw new InvalidOperationException("Control no longer supports 'setValue'. Inspect this window again.");
        var vp = (ValuePattern)pattern;
        if (vp.Current.IsReadOnly || c.IsPassword)
            throw new InvalidOperationException("Protected or read-only field.");
        // The standard Edit UIA provider calls SetFocus before setting a value.
        // WM_SETTEXT updates just that specific Edit child without activating it.
        var child = new IntPtr(c.NativeWindowHandle);
        var name = new StringBuilder(256);
        GetClassNameW(child, name, name.Capacity);
        var cls = name.ToString().ToLowerInvariant();
        if (c.ControlType == ControlType.Edit && IsChild(root, child) &&
            (cls == "edit" || cls.StartsWith("windowsforms10.edit.") || cls.StartsWith("richedit")))
        {
            IntPtr result;
            if ((GetWindowLongW(child, -16) & 0x820) != 0 ||
                SendMessageTimeoutW(child, 0x000C, IntPtr.Zero, text, 2, 2000, out result) == IntPtr.Zero ||
                result == IntPtr.Zero)
                throw new InvalidOperationException("Background edit was refused or timed out.");
            return;
        }
        vp.SetValue(text);
    }

    private static InvalidOperationException TranslateBackgroundException(Exception ex, IntPtr hwnd, int pid, string action)
    {
        if (!IsWindow(hwnd))
            return new InvalidOperationException("Background window closed or no longer exists. List windows and inspect again.");
        if (IsIconic(hwnd))
            return new InvalidOperationException("Background window was minimized. Restore it and inspect again.");
        uint currentPid;
        GetWindowThreadProcessId(hwnd, out currentPid);
        if (!IsWindowVisible(hwnd) || (int)currentPid != pid)
            return new InvalidOperationException("Background window changed or is no longer visible. Inspect again.");
        if (ex is ElementNotAvailableException)
            return new InvalidOperationException("Window or control is no longer available (it may have closed or re-rendered). Inspect this window again.");
        if (ex is ElementNotEnabledException)
            return new InvalidOperationException("Control is currently disabled and cannot accept '" + action + "'. Inspect this window again.");
        if (ex is UnauthorizedAccessException)
            return new InvalidOperationException("Access denied by Windows UI Automation (the target window may be elevated/administrator).");
        if (ex is TimeoutException)
            return new InvalidOperationException("Background action '" + action + "' timed out waiting for the window to respond. Inspect before retrying.");
        var comEx = ex as COMException;
        if (comEx != null)
        {
            uint hr = unchecked((uint)comEx.HResult);
            switch (hr)
            {
                case 0x80040201: // UIA_E_ELEMENTNOTAVAILABLE
                    return new InvalidOperationException("Window or control is no longer available (it may have closed or re-rendered). Inspect this window again.");
                case 0x80040200: // UIA_E_ELEMENTNOTENABLED
                    return new InvalidOperationException("Control is currently disabled and cannot accept '" + action + "'. Inspect this window again.");
                case 0x80070005: // E_ACCESSDENIED
                    return new InvalidOperationException("Access denied by Windows UI Automation (the target window may be elevated/administrator).");
                case 0x80131505: // UIA_E_TIMEOUT
                case 0x800705B4: // ERROR_TIMEOUT
                    return new InvalidOperationException("Background action '" + action + "' timed out waiting for the window to respond. Inspect before retrying.");
                case 0x80040202: // UIA_E_NOCLICKABLEPOINT
                    return new InvalidOperationException("Control has no actionable point in UI Automation. Inspect this window again.");
                case 0x80040204: // UIA_E_NOTSUPPORTED
                    return new InvalidOperationException("Control no longer supports '" + action + "'. Inspect this window again.");
                case 0x80010108: // RPC_E_DISCONNECTED
                case 0x800706BA: // RPC_S_SERVER_UNAVAILABLE
                case 0x80070578: // ERROR_INVALID_WINDOW_HANDLE
                    return new InvalidOperationException("Window or control is no longer available (the target app disconnected or closed). List windows and inspect again.");
                default:
                    return new InvalidOperationException("Background '" + action + "' failed in Windows UI Automation (0x" + hr.ToString("X8") + "): the control or window may have changed, closed, or rejected the action. Inspect this window again.");
            }
        }
        if (ex is InvalidOperationException && !string.IsNullOrEmpty(ex.Message))
            return (InvalidOperationException)ex;
        return new InvalidOperationException("Background '" + action + "' failed: " + (string.IsNullOrEmpty(ex.Message) ? ex.GetType().Name : ex.Message) + ". Inspect this window again.");
    }

    public static object Background(string id, int pid, string title, string action, string key, string text, string query, string[] roles, int offset, int limit)
    {
        var hwnd = ParseHwnd(id);
        if (!IsWindow(hwnd))
            throw new InvalidOperationException("Background window closed or no longer exists. List windows and inspect again.");
        if (IsIconic(hwnd))
            throw new InvalidOperationException("Background window is minimized. Restore it before using background controls.");
        if (!IsWindowVisible(hwnd))
            throw new InvalidOperationException("Background window is not visible. List windows again.");
        var info = BuildWindowInfo(hwnd, GetForegroundWindow());
        if (info == null || (int)info["pid"] != pid || (string)info["title"] != title)
            throw new InvalidOperationException("Background window changed since inspection. Inspect again.");
        try
        {
            var root = AutomationElement.FromHandle(hwnd);
            var walker = TreeWalker.ControlViewWalker;
            if (action == "inspect")
            {
                inspections.Remove(id);
                inspectionOrder.Remove(id);
                var page = new Dictionary<string, AutomationElement>();
                var wanted = new HashSet<string>((roles ?? new string[0]).Select(s => s.Trim()).Where(s => s.Length > 0), StringComparer.OrdinalIgnoreCase);
                query = (query ?? "").Trim();
                int totalControls = 0, matchedControls = 0;
                if (limit < 1 || limit > 250) limit = 250;
                var controls = new List<Dictionary<string, object>>();
                var queue = new Queue<Tuple<AutomationElement, bool>>();
                var cache = InspectionCache();
                queue.Enqueue(Tuple.Create(root.GetUpdatedCache(cache), false));
                int visited = 0;
                bool truncated = false;
                while (queue.Count > 0)
                {
                    var node = queue.Dequeue();
                    var el = node.Item1;
                    bool insideItem = node.Item2;
                    visited++;
                    try
                    {
                        var cur = el.Cached;
                        if (cur.IsPassword) continue;
                        bool childInsideItem = insideItem || IsItemContainerType(cur.ControlType);
                        var children = visited == 1 ? DirectChildren(el, walker, cache, hwnd, pid)
                            : WalkChildren(el, walker, cache);
                        foreach (var child in children)
                        {
                            if (visited + queue.Count >= 2500) { truncated = true; break; }
                            queue.Enqueue(Tuple.Create(child, childInsideItem));
                        }
                        if (cur.ProcessId != pid || !cur.IsEnabled || cur.IsOffscreen || cur.ControlType == null) continue;
                        var actions = new List<string>();
                        object pattern;
                        string value = null;
                        if (el.TryGetCachedPattern(InvokePattern.Pattern, out pattern)) actions.Add("invoke");
                        if (el.TryGetCachedPattern(TogglePattern.Pattern, out pattern))
                        {
                            actions.Add("toggle");
                            value = ((TogglePattern)pattern).Current.ToggleState.ToString();
                        }
                        if (el.TryGetCachedPattern(SelectionItemPattern.Pattern, out pattern))
                        {
                            actions.Add("select");
                            value = ((SelectionItemPattern)pattern).Current.IsSelected.ToString();
                        }
                        if (el.TryGetCachedPattern(ValuePattern.Pattern, out pattern))
                        {
                            var vp = ((ValuePattern)pattern).Current;
                            if (!vp.IsReadOnly && AllowsBackgroundSetValue(cur.ControlType, insideItem))
                                actions.Add("setValue");
                            value = vp.Value;
                        }
                        if (actions.Count == 0) continue;
                        string role;
                        string token = ControlKey(el, true, out role);
                        var name = (string.IsNullOrEmpty(cur.Name) ? cur.AutomationId : cur.Name) ?? "";
                        totalControls++;
                        if (wanted.Count != 0 && !wanted.Contains(role)) continue;
                        if (query.Length > 0 && name.IndexOf(query, StringComparison.OrdinalIgnoreCase) < 0 &&
                            role.IndexOf(query, StringComparison.OrdinalIgnoreCase) < 0 &&
                            (value ?? "").IndexOf(query, StringComparison.OrdinalIgnoreCase) < 0) continue;
                        if (matchedControls++ < offset || controls.Count >= limit) continue;
                        var item = new Dictionary<string, object> {
                            { "key", token }, { "role", role },
                            { "name", name }, { "actions", actions }
                        };
                        if (value != null) item["value"] = value.Substring(0, Math.Min(value.Length, 160));
                        page[token] = el;
                        controls.Add(item);
                    }
                    catch (ElementNotAvailableException) { }
                    catch (InvalidOperationException) { }
                    catch (COMException) { }
                }
                if (inspectionOrder.Count >= 16)
                {
                    inspections.Remove(inspectionOrder[0]);
                    inspectionOrder.RemoveAt(0);
                }
                inspections[id] = page;
                inspectionOrder.Add(id);
                return new { controls, truncated, totalControls, matchedControls };
            }

            AutomationElement target;
            string targetRole;
            Dictionary<string, AutomationElement> background;
            if (!inspections.TryGetValue(id, out background) || !background.TryGetValue(key, out target) || !CanUse(target, pid) || ControlKey(target, false, out targetRole) != key)
                throw new InvalidOperationException("Stale, disabled or protected background control. Inspect again.");
            var parent = target;
            for (int i = 0; i < 64 && parent != null && !Automation.Compare(root, parent); i++)
                parent = walker.GetParent(parent);
            if (parent == null || !Automation.Compare(root, parent))
                throw new InvalidOperationException("Control no longer belongs to this window. Inspect again.");
            object pat;
            switch (action)
            {
                case "invoke":
                    if (!PressBackgroundButton(target, hwnd))
                    {
                        if (!target.TryGetCurrentPattern(InvokePattern.Pattern, out pat) || pat == null)
                            throw new InvalidOperationException("Control no longer supports 'invoke'. Inspect this window again.");
                        ((InvokePattern)pat).Invoke();
                    }
                    break;
                case "toggle":
                    if (!PressBackgroundButton(target, hwnd))
                    {
                        if (!target.TryGetCurrentPattern(TogglePattern.Pattern, out pat) || pat == null)
                            throw new InvalidOperationException("Control no longer supports 'toggle'. Inspect this window again.");
                        ((TogglePattern)pat).Toggle();
                    }
                    break;
                case "select":
                    if (!target.TryGetCurrentPattern(SelectionItemPattern.Pattern, out pat) || pat == null)
                        throw new InvalidOperationException("Control no longer supports 'select'. Inspect this window again.");
                    ((SelectionItemPattern)pat).Select();
                    break;
                case "setValue": SetBackgroundValue(target, hwnd, text); break;
                default: throw new InvalidOperationException("Unsupported background action.");
            }
            return new { dispatched = true };
        }
        catch (InvalidOperationException)
        {
            throw;
        }
        catch (Exception ex)
        {
            throw TranslateBackgroundException(ex, hwnd, pid, action);
        }
    }

    // --- Clipboard ---
    public static string GetClipboardText()
    {
        try
        {
            return Clipboard.ContainsText() ? Clipboard.GetText() : "";
        }
        catch
        {
            return "";
        }
    }

    public static void SetClipboardText(string text)
    {
        if (string.IsNullOrEmpty(text))
        {
            Clipboard.Clear();
        }
        else
        {
            Clipboard.SetText(text);
        }
    }
}
'@

Add-Type -TypeDefinition $nativeSource -ReferencedAssemblies @(
    'System.Drawing',
    'System.Windows.Forms',
    'Accessibility',
    'UIAutomationClient',
    'UIAutomationTypes',
    'WindowsBase',
    'System.Core'
)

[T3ComputerUseNative]::InitDpiAwareness()

function ConvertTo-StringArray($val) {
    if ($null -eq $val) { return [string[]]@() }
    return [string[]]@($val | ForEach-Object { [string]$_ })
}

function Handle-Request($req) {
    $method = [string]$req.method
    $p = $req.params

    switch ($method) {
        'ping' {
            return @{ ok = $true; dpiAware = [T3ComputerUseNative]::DpiAware }
        }
        'getStatus' {
            return @{
                platform = 'windows'
                driverName = 'windows-win32-uia'
                dpiAware = [T3ComputerUseNative]::DpiAware
                virtualBounds = [T3ComputerUseNative]::GetVirtualBounds()
                displays = @([T3ComputerUseNative]::GetDisplays())
                cursor = [T3ComputerUseNative]::GetCursor()
                activeWindow = [T3ComputerUseNative]::GetActiveWindow()
                permissions = @{
                    screenCapture = 'not_required'
                    inputControl = 'not_required'
                    accessibility = 'not_required'
                    notes = 'Windows Win32 SendInput + GDI+ + UI Automation ready. Note: elevated (Administrator) target windows require running T3 Code elevated.'
                }
            }
        }
        'getDisplays' {
            return @{ displays = @([T3ComputerUseNative]::GetDisplays()) }
        }
        'getCursorPosition' {
            return [T3ComputerUseNative]::GetCursor()
        }
        'screenshot' {
            $displays = [T3ComputerUseNative]::GetDisplays()
            $vb = [T3ComputerUseNative]::GetVirtualBounds()
            $originX = [int]$vb['x']
            $originY = [int]$vb['y']
            $width = [int]$vb['width']
            $height = [int]$vb['height']
            $displayIdx = $null
            $label = 'virtual-desktop'

            if ($null -ne $p.region) {
                $originX = [int]$p.region.x
                $originY = [int]$p.region.y
                $width = [int]$p.region.width
                $height = [int]$p.region.height
                $label = "region:$originX,$originY,${width}x${height}"
            } elseif ($null -ne $p.windowId -and [string]$p.windowId -ne '') {
                $wins = [T3ComputerUseNative]::ListWindows()
                $win = $wins | Where-Object { $_['id'] -eq [string]$p.windowId } | Select-Object -First 1
                if ($null -eq $win) {
                    throw "Window not found or hidden: $($p.windowId)"
                }
                if ($win['isMinimized']) {
                    throw "Cannot capture minimized window '$($win['title'])'. Restore or focus it first."
                }
                $wb = $win['bounds']
                $originX = [int]$wb['x']
                $originY = [int]$wb['y']
                $width = [int]$wb['width']
                $height = [int]$wb['height']
                $label = "window:$($win['title'])"
            } elseif ($p.display -eq 'all') {
                $label = 'display:all'
            } elseif ($null -ne $p.display) {
                $idx = [int]$p.display
                if ($idx -lt 0 -or $idx -ge $displays.Count) {
                    throw "Display index $idx out of range (0..$($displays.Count - 1))."
                }
                $d = $displays[$idx]
                $db = $d['bounds']
                $originX = [int]$db['x']
                $originY = [int]$db['y']
                $width = [int]$db['width']
                $height = [int]$db['height']
                $displayIdx = $idx
                $label = "display:$idx"
            } else {
                $primary = $displays | Where-Object { $_['primary'] -eq $true } | Select-Object -First 1
                if ($null -eq $primary -and $displays.Count -gt 0) { $primary = $displays[0] }
                if ($null -ne $primary) {
                    $db = $primary['bounds']
                    $originX = [int]$db['x']
                    $originY = [int]$db['y']
                    $width = [int]$db['width']
                    $height = [int]$db['height']
                    $displayIdx = [int]$primary['index']
                    $label = "display:$displayIdx"
                }
            }

            $maxW = if ($null -ne $p.maxWidth) { [int]$p.maxWidth } else { 1280 }
            $maxH = if ($null -ne $p.maxHeight) { [int]$p.maxHeight } else { 0 }
            $fmt = if ($null -ne $p.format) { [string]$p.format } else { 'jpeg' }
            $qual = if ($null -ne $p.quality) { [int]$p.quality } else { 85 }
            $showCursor = if ($null -ne $p.showCursor) { [bool]$p.showCursor } else { $true }

            return [T3ComputerUseNative]::CaptureScreenshot(
                $originX, $originY, $width, $height,
                $maxW, $maxH, $fmt, $qual, $showCursor,
                $displayIdx, $label
            )
        }
        'mouseMove' {
            $smooth = if ($null -ne $p.smooth) { [bool]$p.smooth } else { $false }
            $dur = if ($null -ne $p.durationMs) { [int]$p.durationMs } else { 150 }
            return [T3ComputerUseNative]::MouseMove([int]$p.x, [int]$p.y, $smooth, $dur)
        }
        'mouseClick' {
            $x = if ($null -ne $p.x) { [Nullable[int]][int]$p.x } else { [Nullable[int]]$null }
            $y = if ($null -ne $p.y) { [Nullable[int]][int]$p.y } else { [Nullable[int]]$null }
            $btn = if ($null -ne $p.button) { [string]$p.button } else { 'left' }
            $cnt = if ($null -ne $p.clickCount) { [int]$p.clickCount } else { 1 }
            $mods = ConvertTo-StringArray $p.modifiers
            $hold = if ($null -ne $p.holdMs) { [int]$p.holdMs } else { 0 }
            return [T3ComputerUseNative]::MouseClick($x, $y, $btn, $cnt, $mods, $hold)
        }
        'mouseDown' {
            $x = if ($null -ne $p.x) { [Nullable[int]][int]$p.x } else { [Nullable[int]]$null }
            $y = if ($null -ne $p.y) { [Nullable[int]][int]$p.y } else { [Nullable[int]]$null }
            $btn = if ($null -ne $p.button) { [string]$p.button } else { 'left' }
            return [T3ComputerUseNative]::MouseDown($btn, $x, $y)
        }
        'mouseUp' {
            $x = if ($null -ne $p.x) { [Nullable[int]][int]$p.x } else { [Nullable[int]]$null }
            $y = if ($null -ne $p.y) { [Nullable[int]][int]$p.y } else { [Nullable[int]]$null }
            $btn = if ($null -ne $p.button) { [string]$p.button } else { 'left' }
            return [T3ComputerUseNative]::MouseUp($btn, $x, $y)
        }
        'mouseDrag' {
            $btn = if ($null -ne $p.button) { [string]$p.button } else { 'left' }
            $dur = if ($null -ne $p.durationMs) { [int]$p.durationMs } else { 250 }
            $steps = if ($null -ne $p.steps) { [int]$p.steps } else { 20 }
            return [T3ComputerUseNative]::MouseDrag([int]$p.fromX, [int]$p.fromY, [int]$p.toX, [int]$p.toY, $btn, $dur, $steps)
        }
        'mouseScroll' {
            $x = if ($null -ne $p.x) { [Nullable[int]][int]$p.x } else { [Nullable[int]]$null }
            $y = if ($null -ne $p.y) { [Nullable[int]][int]$p.y } else { [Nullable[int]]$null }
            $dx = if ($null -ne $p.deltaX) { [int]$p.deltaX } else { 0 }
            $dy = if ($null -ne $p.deltaY) { [int]$p.deltaY } else { 0 }
            return [T3ComputerUseNative]::MouseScroll($x, $y, $dx, $dy)
        }
        'typeText' {
            $delay = if ($null -ne $p.delayMs) { [int]$p.delayMs } else { 0 }
            $enter = if ($null -ne $p.pressEnter) { [bool]$p.pressEnter } else { $false }
            [T3ComputerUseNative]::TypeText([string]$p.text, $delay, $enter)
            return @{ ok = $true }
        }
        'keyPress' {
            $mods = ConvertTo-StringArray $p.modifiers
            $rep = if ($null -ne $p.repeat) { [int]$p.repeat } else { 1 }
            $delay = if ($null -ne $p.delayMs) { [int]$p.delayMs } else { 25 }
            [T3ComputerUseNative]::KeyPress([string]$p.key, $mods, $rep, $delay)
            return @{ ok = $true }
        }
        'keyDown' {
            [T3ComputerUseNative]::KeyDown([string]$p.key)
            return @{ ok = $true }
        }
        'keyUp' {
            [T3ComputerUseNative]::KeyUp([string]$p.key)
            return @{ ok = $true }
        }
        'keyHold' {
            [T3ComputerUseNative]::KeyHold([string]$p.key, [int]$p.durationMs)
            return @{ ok = $true }
        }
        'listWindows' {
            return @{ windows = @([T3ComputerUseNative]::ListWindows()) }
        }
        'getActiveWindow' {
            return [T3ComputerUseNative]::GetActiveWindow()
        }
        'focusWindow' {
            return [T3ComputerUseNative]::FocusWindow([string]$p.id)
        }
        'minimizeWindow' {
            [T3ComputerUseNative]::MinimizeWindow([string]$p.id)
            return @{ ok = $true }
        }
        'maximizeWindow' {
            [T3ComputerUseNative]::MaximizeWindow([string]$p.id)
            return @{ ok = $true }
        }
        'restoreWindow' {
            [T3ComputerUseNative]::RestoreWindow([string]$p.id)
            return @{ ok = $true }
        }
        'resizeWindow' {
            $x = if ($null -ne $p.x) { [Nullable[int]][int]$p.x } else { [Nullable[int]]$null }
            $y = if ($null -ne $p.y) { [Nullable[int]][int]$p.y } else { [Nullable[int]]$null }
            $w = if ($null -ne $p.width) { [Nullable[int]][int]$p.width } else { [Nullable[int]]$null }
            $h = if ($null -ne $p.height) { [Nullable[int]][int]$p.height } else { [Nullable[int]]$null }
            [T3ComputerUseNative]::ResizeWindow([string]$p.id, $x, $y, $w, $h)
            return @{ ok = $true }
        }
        'closeWindow' {
            [T3ComputerUseNative]::CloseWindow([string]$p.id)
            return @{ ok = $true }
        }
        'launchApp' {
            $args = ConvertTo-StringArray $p.args
            return [T3ComputerUseNative]::LaunchApp([string]$p.target, $args)
        }
        'getUiTree' {
            $winId = if ($null -ne $p.windowId) { [string]$p.windowId } else { '' }
            $q = if ($null -ne $p.query) { [string]$p.query } else { '' }
            $roles = ConvertTo-StringArray $p.roles
            $md = if ($null -ne $p.maxDepth) { [int]$p.maxDepth } else { 6 }
            $me = if ($null -ne $p.maxElements) { [int]$p.maxElements } else { 150 }
            $off = if ($null -ne $p.includeOffscreen) { [bool]$p.includeOffscreen } else { $false }
            return [T3ComputerUseNative]::GetUiTree($winId, $q, $roles, $md, $me, $off, [bool]$p.requireComplete)
        }
        'windowAtPoint' {
            return @{ id = [T3ComputerUseNative]::WindowAtPoint([int]$p.x, [int]$p.y) }
        }
        'background' {
            $roles = ConvertTo-StringArray $p.roles
            return [T3ComputerUseNative]::Background([string]$p.window.id, [int]$p.window.pid, [string]$p.window.title, [string]$p.action, [string]$p.key, [string]$p.text, [string]$p.query, $roles, [int]$p.offset, [int]$p.maxControls)
        }
        'getClipboard' {
            return @{ text = [T3ComputerUseNative]::GetClipboardText() }
        }
        'setClipboard' {
            [T3ComputerUseNative]::SetClipboardText([string]$p.text)
            return @{ ok = $true }
        }
        default {
            throw "Unknown native worker method: $method"
        }
    }
}

# Signal readiness to the Node.js host
[Console]::Out.WriteLine((@{ ready = $true; dpiAware = [T3ComputerUseNative]::DpiAware } | ConvertTo-Json -Compress))
[Console]::Out.Flush()

while ($true) {
    $line = [Console]::In.ReadLine()
    if ($null -eq $line) { break }
    if ([string]::IsNullOrWhiteSpace($line)) { continue }

    $id = $null
    try {
        $req = $line | ConvertFrom-Json
        $id = $req.id
        $result = Handle-Request $req
        $resp = @{ id = $id; ok = $true; result = $result }
    } catch {
        $msg = $_.Exception.Message
        if ($null -ne $_.Exception.InnerException -and -not [string]::IsNullOrEmpty($_.Exception.InnerException.Message)) {
            $msg = $_.Exception.InnerException.Message
        }
        $resp = @{ id = $id; ok = $false; error = $msg }
    }

    $json = $resp | ConvertTo-Json -Depth 12 -Compress
    [Console]::Out.WriteLine($json)
    [Console]::Out.Flush()
}
