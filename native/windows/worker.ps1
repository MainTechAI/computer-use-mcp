$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$WarningPreference = 'SilentlyContinue'

[Console]::InputEncoding = New-Object System.Text.UTF8Encoding($false)
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)

Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms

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

    // --- UI Automation client ---
    // The COM client creates elements for native controls several times faster
    // than the managed System.Windows.Automation wrapper. Members named Slot
    // are unused and only keep the vtable order.
    [ComImport, Guid("30CBE57D-D9D0-452A-AB13-7AC5AC4825EE"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IUIAutomation
    {
        int CompareElements(IUIAutomationElement a, IUIAutomationElement b);
        void Slot1(); void Slot2();
        IUIAutomationElement ElementFromHandle(IntPtr hwnd);
        void Slot4(); void Slot5(); void Slot6();
        IUIAutomationElement ElementFromHandleBuildCache(IntPtr hwnd, IUIAutomationCacheRequest cache);
        void Slot8(); void Slot9(); void Slot10();
        IUIAutomationTreeWalker GetControlViewWalker();
        void Slot12(); void Slot13(); void Slot14(); void Slot15(); void Slot16();
        IUIAutomationCacheRequest CreateCacheRequest();
        void Slot18(); void Slot19();
        [return: MarshalAs(UnmanagedType.IUnknown)]
        object CreatePropertyCondition(int property, [MarshalAs(UnmanagedType.Struct)] object value);
    }

    [ComImport, Guid("D22108AA-8AC5-49A5-837B-37BBB3D7591E"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IUIAutomationElement
    {
        void Slot0();
        [return: MarshalAs(UnmanagedType.SafeArray, SafeArraySubType = VarEnum.VT_I4)]
        int[] GetRuntimeId();
        IUIAutomationElement FindFirst(int scope, [MarshalAs(UnmanagedType.IUnknown)] object condition);
        void Slot3(); void Slot4(); void Slot5();
        IUIAutomationElement BuildUpdatedCache(IUIAutomationCacheRequest cache);
        [return: MarshalAs(UnmanagedType.Struct)]
        object GetCurrentPropertyValue(int property);
        void Slot8();
        [return: MarshalAs(UnmanagedType.Struct)]
        object GetCachedPropertyValue(int property);
        void Slot10(); void Slot11(); void Slot12();
        [return: MarshalAs(UnmanagedType.IUnknown)]
        object GetCurrentPattern(int pattern);
    }

    [ComImport, Guid("B32A92B5-BC25-4078-9C08-D7EE95C48E03"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IUIAutomationCacheRequest
    {
        void AddProperty(int property);
    }

    [ComImport, Guid("4042C624-389C-4AFC-A630-9DF854A541FC"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IUIAutomationTreeWalker
    {
        IUIAutomationElement GetParentElement(IUIAutomationElement element);
        IUIAutomationElement GetFirstChildElement(IUIAutomationElement element);
        void Slot2(); void Slot3(); void Slot4(); void Slot5(); void Slot6();
        IUIAutomationElement GetFirstChildElementBuildCache(IUIAutomationElement element, IUIAutomationCacheRequest cache);
        void Slot8();
        IUIAutomationElement GetNextSiblingElementBuildCache(IUIAutomationElement element, IUIAutomationCacheRequest cache);
    }

    [ComImport, Guid("FB377FBE-8EA6-46D5-9C73-6499642D3059"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IUIAutomationInvokePattern { void Invoke(); }

    [ComImport, Guid("94CF8058-9B8D-4AB9-8BFD-4CD0A33C8C70"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IUIAutomationTogglePattern { void Toggle(); }

    [ComImport, Guid("A8EFA66A-0FDA-421A-9194-38021F3578EA"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IUIAutomationSelectionItemPattern { void Select(); }

    [ComImport, Guid("A94CD8B1-0844-4CD6-9D2D-640537AB39E9"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IUIAutomationValuePattern { void SetValue([MarshalAs(UnmanagedType.BStr)] string value); }

    // Property and pattern IDs from UIAutomationClient.h.
    private const int BoundsId = 30001, ProcessId = 30002, ControlTypeId = 30003, NameId = 30005,
        EnabledId = 30010, AutomationIdId = 30011, ClassNameId = 30012, PasswordId = 30019,
        HandleId = 30020, OffscreenId = 30022, HasInvokeId = 30031, HasSelectId = 30036,
        HasToggleId = 30041, HasValueId = 30043, ValueId = 30045, ReadOnlyId = 30046,
        SelectedId = 30079, ToggleStateId = 30086;
    private const int InvokePatternId = 10000, ValuePatternId = 10002, SelectionItemPatternId = 10010,
        TogglePatternId = 10015;

    private static readonly string[] ControlTypes = {
        "Button", "Calendar", "CheckBox", "ComboBox", "Edit", "Hyperlink", "Image", "ListItem", "List", "Menu",
        "MenuBar", "MenuItem", "ProgressBar", "RadioButton", "ScrollBar", "Slider", "Spinner", "StatusBar", "Tab",
        "TabItem", "Text", "ToolBar", "ToolTip", "Tree", "TreeItem", "Custom", "Group", "Thumb", "DataGrid",
        "DataItem", "Document", "SplitButton", "Window", "Pane", "Header", "HeaderItem", "Table", "TitleBar",
        "Separator", "SemanticZoom", "AppBar"
    };

    private static IUIAutomation automation;
    private static IUIAutomationTreeWalker controlWalker;
    private static IUIAutomationCacheRequest inspectionCache;

    // Batch metadata with traversal. Field contents and dispatch checks stay live.
    private static void InitAutomation()
    {
        if (automation != null) return;
        // CUIAutomation8 is available on Windows 8 and later.
        var client = (IUIAutomation)Activator.CreateInstance(
            Type.GetTypeFromCLSID(new Guid("E22AD333-B25F-460C-83D0-0581107395C9"), true));
        controlWalker = client.GetControlViewWalker();
        inspectionCache = client.CreateCacheRequest();
        foreach (var id in new[] { BoundsId, ProcessId, ControlTypeId, NameId, EnabledId, AutomationIdId,
            ClassNameId, PasswordId, HandleId, OffscreenId, HasInvokeId, HasSelectId, HasToggleId, HasValueId,
            ReadOnlyId, SelectedId, ToggleStateId })
            inspectionCache.AddProperty(id);
        automation = client;
    }

    // One control. Cached for traversal, live for checks before an action.
    private sealed class Control
    {
        public readonly IUIAutomationElement Element;
        private readonly bool live;
        public Control(IUIAutomationElement element, bool live) { Element = element; this.live = live; }
        private object Get(int id)
        {
            return live ? Element.GetCurrentPropertyValue(id) : Element.GetCachedPropertyValue(id);
        }
        private bool Flag(int id) { var v = Get(id); return v is bool && (bool)v; }
        private int Number(int id) { var v = Get(id); return v is int ? (int)v : 0; }
        private string Text(int id) { return Get(id) as string ?? ""; }
        public string Name { get { return Text(NameId); } }
        public string AutomationId { get { return Text(AutomationIdId); } }
        public string ClassName { get { return Text(ClassNameId); } }
        public int Pid { get { return Number(ProcessId); } }
        public int Handle { get { return Number(HandleId); } }
        public int Type { get { return Number(ControlTypeId); } }
        // Null when an app reports no known control type.
        public string Role
        {
            get
            {
                int i = Type - 50000;
                return i >= 0 && i < ControlTypes.Length ? ControlTypes[i] : null;
            }
        }
        public bool IsPassword { get { return Flag(PasswordId); } }
        public bool IsEnabled { get { return Flag(EnabledId); } }
        public bool IsOffscreen { get { return Flag(OffscreenId); } }
        public bool HasInvoke { get { return Flag(HasInvokeId); } }
        public bool HasToggle { get { return Flag(HasToggleId); } }
        public bool HasSelect { get { return Flag(HasSelectId); } }
        public bool HasValue { get { return Flag(HasValueId); } }
        public bool IsReadOnly { get { return Flag(ReadOnlyId); } }
        public bool IsSelected { get { return Flag(SelectedId); } }
        public string ToggleState
        {
            get { int s = Number(ToggleStateId); return s == 0 ? "Off" : s == 1 ? "On" : "Indeterminate"; }
        }
        public double[] Bounds { get { return Get(BoundsId) as double[]; } }
        // Always a separate read, so password contents are never requested.
        public string Value
        {
            get { return IsPassword ? null : Element.GetCurrentPropertyValue(ValueId) as string ?? ""; }
        }
    }

    // Chromium and Electron only build the accessibility tree for page content
    // after a client starts reading the window, and may drop it when idle. The
    // first scan would otherwise return just the title bar buttons.
    private static readonly Dictionary<IntPtr, Stopwatch> emptyPages = new Dictionary<IntPtr, Stopwatch>();

    // False when the window hosts web content that is not readable yet.
    private static bool WaitForWebContent(IntPtr hwnd)
    {
        if (FindWindowExW(hwnd, IntPtr.Zero, "Chrome_RenderWidgetHostHWND", null) == IntPtr.Zero) return true;
        Stopwatch failed;
        // Do not repeat the full wait on every poll of a page that stays empty.
        bool once = emptyPages.TryGetValue(hwnd, out failed) && failed.ElapsedMilliseconds < 30000;
        var page = automation.CreatePropertyCondition(AutomationIdId, "RootWebArea");
        var elapsed = Stopwatch.StartNew();
        while (true)
        {
            try
            {
                var document = automation.ElementFromHandle(hwnd).FindFirst(4 /* TreeScope_Descendants */, page);
                if (document != null && controlWalker.GetFirstChildElement(document) != null)
                {
                    emptyPages.Remove(hwnd);
                    return true;
                }
            }
            catch (COMException) { }
            if (once || elapsed.ElapsedMilliseconds >= 2000) break;
            Thread.Sleep(50);
        }
        if (!once)
        {
            if (emptyPages.Count >= 16) emptyPages.Clear();
            emptyPages[hwnd] = Stopwatch.StartNew();
        }
        return false;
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
        InitAutomation();
        var elements = new List<Dictionary<string, object>>();
        // Content that is still loading cannot prove that a control disappeared.
        bool truncated = !WaitForWebContent(hWnd) && requireComplete;
        var root = new Control(automation.ElementFromHandleBuildCache(hWnd, inspectionCache), false);
        int rootPid = winInfo != null ? (int)winInfo["pid"] : 0;

        int depthLimit = Math.Max(1, Math.Min(15, maxDepth > 0 ? maxDepth : 6));
        int elemLimit = Math.Max(1, Math.Min(500, maxElements > 0 ? maxElements : 150));
        var roleSet = (roles != null && roles.Length > 0)
            ? new HashSet<string>(roles.Select(r => r.Trim().ToLowerInvariant()))
            : null;
        string qLower = string.IsNullOrWhiteSpace(query) ? null : query.Trim().ToLowerInvariant();

        var queue = new Queue<Tuple<Control, int>>();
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
                bool isOffscreen = el.IsOffscreen;
                if (isOffscreen && !includeOffscreen && depth > 0)
                {
                    continue;
                }

                string controlType = el.Role ?? "Unknown";
                string name = el.Name;
                string autoId = el.AutomationId;
                bool isPassword = el.IsPassword;
                bool isEnabled = el.IsEnabled;

                var rect = el.Bounds;
                bool hasRect = rect != null && rect.Length == 4 && !double.IsInfinity(rect[2]) && !double.IsInfinity(rect[3]) && rect[2] > 0 && rect[3] > 0;

                string val = null;
                string toggleState = null;
                bool valueTruncated = false;
                if (isPassword)
                {
                    val = "[REDACTED]";
                }
                else
                {
                    if (el.HasValue)
                    {
                        string rawVal = el.Value;
                        valueTruncated = rawVal.Length > 160;
                        val = valueTruncated ? rawVal.Substring(0, 160) + "..." : rawVal;
                    }
                    if (el.HasToggle) toggleState = el.ToggleState;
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
                    int bx = (int)Math.Round(rect[0]);
                    int by = (int)Math.Round(rect[1]);
                    int bw = Math.Max(1, (int)Math.Round(rect[2]));
                    int bh = Math.Max(1, (int)Math.Round(rect[3]));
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
                    var children = depth == 0 ? DirectChildren(el, hWnd, rootPid) : WalkChildren(el);
                    foreach (var child in children)
                    {
                        if (depth >= depthLimit || visited + queue.Count >= maxVisited) { truncated = true; break; }
                        queue.Enqueue(Tuple.Create(child, depth + 1));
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
    private static readonly Dictionary<string, Dictionary<string, IUIAutomationElement>> inspections =
        new Dictionary<string, Dictionary<string, IUIAutomationElement>>();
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
        public Control[] Elements;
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

    // Standard buttons and labels without child windows have no accessible
    // children. Asking each one anyway dominates repeated scans of dense forms.
    private static bool IsNativeLeaf(Control el)
    {
        if (el.Handle == 0) return false;
        var cls = el.ClassName.ToLowerInvariant();
        return (cls == "button" || cls == "static" || cls.StartsWith("windowsforms10.button.") ||
            cls.StartsWith("windowsforms10.static.")) &&
            FindWindowExW(new IntPtr(el.Handle), IntPtr.Zero, null, null) == IntPtr.Zero;
    }

    private static IEnumerable<Control> WalkChildren(Control parent)
    {
        if (IsNativeLeaf(parent)) yield break;
        for (var child = controlWalker.GetFirstChildElementBuildCache(parent.Element, inspectionCache); child != null;
            child = controlWalker.GetNextSiblingElementBuildCache(child, inspectionCache))
            yield return new Control(child, false);
    }

    private static IEnumerable<Control> DirectChildren(Control root, IntPtr hwnd, int pid)
    {
        // Reading another window must not discard this window's list.
        var previous = recentChildren;
        if (previous != null && previous.Root == hwnd) recentChildren = null;
        var cls = root.ClassName;
        bool native = cls == "#32770" || cls.StartsWith("WindowsForms10.Window.", StringComparison.OrdinalIgnoreCase);
        var handles = native ? NativeChildren(hwnd) : null;
        if (handles == null || handles.Length < 32)
            return WalkChildren(root);
        if (previous != null && previous.Root == hwnd && previous.Pid == pid &&
            previous.Age.ElapsedMilliseconds < 15000 && previous.Handles.SequenceEqual(handles))
        {
            try
            {
                var refreshed = new List<Control>();
                foreach (var old in previous.Elements)
                {
                    var current = new Control(old.Element.BuildUpdatedCache(inspectionCache), false);
                    if (current.Handle != old.Handle || current.Pid != pid || current.Type != old.Type)
                        break;
                    refreshed.Add(current);
                }
                if (refreshed.Count == previous.Elements.Length && handles.SequenceEqual(NativeChildren(hwnd) ?? new int[0]))
                {
                    recentChildren = previous;
                    return refreshed;
                }
            }
            catch (InvalidOperationException) { }
            catch (COMException) { }
        }
        // Keep the 2,500-node limit, including the root and one lookahead for truncation.
        var children = WalkChildren(root).Take(2500).ToArray();
        // Virtualized lists and mixed native/virtual content always use the walker.
        if (children.Length < 2500 &&
            children.All(e => e.Pid == pid && !e.IsPassword && (e.Handle != 0 || e.Role == "TitleBar")) &&
            children.Select(e => e.Handle).Where(h => h != 0).SequenceEqual(handles))
            recentChildren = new ChildIndex { Root = hwnd, Pid = pid, Handles = handles, Elements = children };
        return children;
    }

    private static string ControlKey(Control el)
    {
        // File Explorer can expose actionable elements without a UIA type.
        // Skip them during inspection and reject refs that lose their identity.
        var runtimeId = el.Element.GetRuntimeId();
        if (el.Role == null || runtimeId == null || runtimeId.Length == 0)
            throw new InvalidOperationException("Background control has no stable identity.");
        var automationId = el.AutomationId;
        return string.Join(".", runtimeId) + ":" + el.Type + ":" +
            automationId.Length + ":" + automationId + ":" + el.Name;
    }

    private static bool CanUse(Control el, int pid)
    {
        return el.Pid == pid && el.IsEnabled && !el.IsOffscreen && !el.IsPassword;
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

    private static bool PressBackgroundButton(Control target, IntPtr root)
    {
        var child = new IntPtr(target.Handle);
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

    private static bool IsItemContainerType(string role)
    {
        return role == "ListItem" || role == "TreeItem" || role == "DataItem";
    }

    private static bool AllowsBackgroundSetValue(string role, bool insideItem)
    {
        return !insideItem && role != null && role != "ScrollBar" && !IsItemContainerType(role);
    }

    private static bool HasItemContainerAncestor(Control target, IUIAutomationElement root)
    {
        var cur = target.Element;
        for (int i = 0; i < 32 && cur != null; i++)
        {
            if (IsItemContainerType(new Control(cur, true).Role)) return true;
            if (automation.CompareElements(root, cur) != 0) break;
            cur = controlWalker.GetParentElement(cur);
        }
        return false;
    }

    private static object RequirePattern(Control target, int pattern, string action)
    {
        var found = target.Element.GetCurrentPattern(pattern);
        if (found == null)
            throw new InvalidOperationException("Control no longer supports '" + action + "'. Inspect this window again.");
        return found;
    }

    private static void SetBackgroundValue(Control target, IUIAutomationElement rootElement, IntPtr root, string text)
    {
        if (!AllowsBackgroundSetValue(target.Role, false) || HasItemContainerAncestor(target, rootElement))
            throw new InvalidOperationException("Refusing setValue on list, tree, data item, or scrollbar controls to avoid unintended inline edits or file renames.");
        var vp = (IUIAutomationValuePattern)RequirePattern(target, ValuePatternId, "setValue");
        if (target.IsReadOnly || target.IsPassword)
            throw new InvalidOperationException("Protected or read-only field.");
        // The standard Edit UIA provider calls SetFocus before setting a value.
        // WM_SETTEXT updates just that specific Edit child without activating it.
        var child = new IntPtr(target.Handle);
        var name = new StringBuilder(256);
        GetClassNameW(child, name, name.Capacity);
        var cls = name.ToString().ToLowerInvariant();
        if (target.Role == "Edit" && IsChild(root, child) &&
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
            InitAutomation();
            if (action == "inspect")
            {
                inspections.Remove(id);
                inspectionOrder.Remove(id);
                var page = new Dictionary<string, IUIAutomationElement>();
                var wanted = new HashSet<string>((roles ?? new string[0]).Select(s => s.Trim()).Where(s => s.Length > 0), StringComparer.OrdinalIgnoreCase);
                query = (query ?? "").Trim();
                int totalControls = 0, matchedControls = 0;
                if (limit < 1 || limit > 250) limit = 250;
                var controls = new List<Dictionary<string, object>>();
                bool truncated = !WaitForWebContent(hwnd);
                var queue = new Queue<Tuple<Control, bool>>();
                queue.Enqueue(Tuple.Create(new Control(automation.ElementFromHandleBuildCache(hwnd, inspectionCache), false), false));
                int visited = 0;
                while (queue.Count > 0)
                {
                    var node = queue.Dequeue();
                    var el = node.Item1;
                    bool insideItem = node.Item2;
                    visited++;
                    try
                    {
                        if (el.IsPassword) continue;
                        string role = el.Role;
                        bool childInsideItem = insideItem || IsItemContainerType(role);
                        var children = visited == 1 ? DirectChildren(el, hwnd, pid) : WalkChildren(el);
                        foreach (var child in children)
                        {
                            if (visited + queue.Count >= 2500) { truncated = true; break; }
                            queue.Enqueue(Tuple.Create(child, childInsideItem));
                        }
                        if (el.Pid != pid || !el.IsEnabled || el.IsOffscreen || role == null) continue;
                        var actions = new List<string>();
                        string value = null;
                        if (el.HasInvoke) actions.Add("invoke");
                        if (el.HasToggle)
                        {
                            actions.Add("toggle");
                            value = el.ToggleState;
                        }
                        if (el.HasSelect)
                        {
                            actions.Add("select");
                            value = el.IsSelected.ToString();
                        }
                        if (el.HasValue)
                        {
                            if (!el.IsReadOnly && AllowsBackgroundSetValue(role, insideItem))
                                actions.Add("setValue");
                            value = el.Value;
                        }
                        if (actions.Count == 0) continue;
                        string token = ControlKey(el);
                        var name = string.IsNullOrEmpty(el.Name) ? el.AutomationId : el.Name;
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
                        page[token] = el.Element;
                        controls.Add(item);
                    }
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

            Dictionary<string, IUIAutomationElement> background;
            IUIAutomationElement element;
            if (!inspections.TryGetValue(id, out background) || !background.TryGetValue(key, out element))
                throw new InvalidOperationException("Stale, disabled or protected background control. Inspect again.");
            var target = new Control(element, true);
            if (!CanUse(target, pid) || ControlKey(target) != key)
                throw new InvalidOperationException("Stale, disabled or protected background control. Inspect again.");
            var root = automation.ElementFromHandle(hwnd);
            var parent = element;
            for (int i = 0; i < 64 && parent != null && automation.CompareElements(root, parent) == 0; i++)
                parent = controlWalker.GetParentElement(parent);
            if (parent == null || automation.CompareElements(root, parent) == 0)
                throw new InvalidOperationException("Control no longer belongs to this window. Inspect again.");
            switch (action)
            {
                case "invoke":
                    if (!PressBackgroundButton(target, hwnd))
                        ((IUIAutomationInvokePattern)RequirePattern(target, InvokePatternId, action)).Invoke();
                    break;
                case "toggle":
                    if (!PressBackgroundButton(target, hwnd))
                        ((IUIAutomationTogglePattern)RequirePattern(target, TogglePatternId, action)).Toggle();
                    break;
                case "select":
                    ((IUIAutomationSelectionItemPattern)RequirePattern(target, SelectionItemPatternId, action)).Select();
                    break;
                case "setValue": SetBackgroundValue(target, root, hwnd, text); break;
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
