using System.Runtime.InteropServices;

namespace RustyPreview;

internal sealed class PauseTray : IDisposable
{
    internal enum Command { Reinstall, Show, StartOrFinish, Snooze, Hold, Exit }
    private const uint Callback = 0x8000 + 116;
    private const nuint SubclassId = 0x50415553;
    private readonly nint window;
    private readonly Action<Command> dispatch;
    private readonly WindowProc callback;
    private readonly uint taskbarCreated;
    private bool attached;
    private nint icon;
    private string tip = "";
    private bool resting, held, canSnooze;
    private string startLabel = "Start break";
    private string snoozeLabel = "Snooze";
    internal bool Available { get; private set; }

    internal PauseTray(nint hwnd, Action<Command> onCommand)
    {
        window = hwnd;
        callback = Receive;
        dispatch = onCommand;
        taskbarCreated = RegisterWindowMessageW("TaskbarCreated");
    }

    private Notification Data() => new()
    {
        Size = (uint)Marshal.SizeOf<Notification>(), Window = window, Id = 1,
        Tip = tip, Message = "", Title = "", Version = 4
    };

    internal void Install()
    {
        if (Available) return;
        if (!attached) attached = SetWindowSubclass(window, callback, SubclassId, 0);
        if (!attached) return;
        if (icon == 0)
            icon = LoadImageW(0, Path.Combine(AppContext.BaseDirectory, "App.ico"), 1, GetSystemMetrics(49), GetSystemMetrics(50), 0x10);
        if (icon == 0) return;
        var data = Data();
        data.Flags = 0x87; // NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP
        data.Callback = Callback;
        data.Icon = icon;
        if (!Shell_NotifyIconW(0, ref data)) return;
        Available = Shell_NotifyIconW(4, ref data);
        if (!Available) Shell_NotifyIconW(2, ref data);
    }

    internal void Update(string text, string start, string snooze, bool inBreak, bool onHold,
        bool allowSnooze, string? reminder, bool withdraw)
    {
        (resting, held, canSnooze, startLabel, snoozeLabel) = (inBreak, onHold, allowSnooze, start, snooze);
        bool changed = tip != text;
        tip = text;
        if (!Available || (!changed && reminder is null && !withdraw)) return;
        var data = Data();
        data.Flags = 0x84; // NIF_TIP | NIF_SHOWTIP
        if (reminder is not null)
        {
            data.Flags |= 0x50; // NIF_INFO | NIF_REALTIME
            data.InfoFlags = 0x91; // NIIF_INFO | NIIF_NOSOUND | NIIF_RESPECT_QUIET_TIME
            data.Title = reminder;
            data.Message = "A good time to step away. Click to start a break or snooze.";
        }
        else if (withdraw) data.Flags |= 0x10;
        if (Shell_NotifyIconW(1, ref data)) return;
        Shell_NotifyIconW(2, ref data);
        Available = false;
        dispatch(Command.Reinstall);
    }

    private nint Receive(nint hwnd, uint msg, nuint wp, nint lp, nuint id, nuint context)
    {
        if (msg == Callback)
        {
            switch ((uint)lp & 0xffff)
            {
                case 0x400: // NIN_SELECT
                case 0x401: // NIN_KEYSELECT
                case 0x405: // NIN_BALLOONUSERCLICK
                    dispatch(Command.Show);
                    break;
                case 0x7B:
                    Menu(unchecked((short)wp), unchecked((short)(wp >> 16)));
                    break;
            }
            return 0;
        }
        if (msg == taskbarCreated && msg != 0)
        {
            Available = false;
            dispatch(Command.Reinstall);
        }
        return DefSubclassProc(hwnd, msg, wp, lp);
    }

    private void Menu(int x, int y)
    {
        var menu = CreatePopupMenu();
        if (menu == 0) { dispatch(Command.Show); return; }
        try
        {
            void Add(Command action, string text, bool enabled = true) =>
                AppendMenuW(menu, enabled ? 0u : 1u, (nuint)action, text);
            if (tip.Length > 0) Add(Command.Reinstall, tip, false);
            Add(Command.Show, "Open Pause");
            AppendMenuW(menu, 0x800, 0, "");
            Add(Command.StartOrFinish, resting ? "Finish break early" : startLabel, !held);
            Add(Command.Snooze, snoozeLabel, canSnooze);
            Add(Command.Hold, held ? "Resume timer" : "Hold timer");
            AppendMenuW(menu, 0x800, 0, "");
            Add(Command.Exit, "Exit Pause");
            if (x == -1 && y == -1 && GetCursorPos(out var point)) (x, y) = (point.X, point.Y);
            SetForegroundWindow(window);
            uint selected = TrackPopupMenuEx(menu, 0x182, x, y, window, 0);
            PostMessageW(window, 0, 0, 0);
            if (selected != 0) dispatch((Command)selected);
        }
        finally { DestroyMenu(menu); }
    }

    internal void RequestExit() => PostMessageW(window, 0x10, 0, 0);

    public void Dispose()
    {
        var data = Data();
        if (Available) Shell_NotifyIconW(2, ref data);
        if (attached) RemoveWindowSubclass(window, callback, SubclassId);
        if (icon != 0) DestroyIcon(icon);
        Available = attached = false;
        icon = 0;
    }

    private delegate nint WindowProc(nint hwnd, uint message, nuint wp, nint lp, nuint id, nuint context);

    [StructLayout(LayoutKind.Sequential)]
    private struct Point { internal int X, Y; }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct Notification
    {
        internal uint Size;
        internal nint Window;
        internal uint Id, Flags, Callback;
        internal nint Icon;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] internal string Tip;
        internal uint State, StateMask;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 256)] internal string Message;
        internal uint Version;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 64)] internal string Title;
        internal uint InfoFlags;
        internal Guid Guid;
        internal nint BalloonIcon;
    }

    [DllImport("comctl32.dll")] private static extern bool SetWindowSubclass(nint hwnd, WindowProc proc, nuint id, nuint data);
    [DllImport("comctl32.dll")] private static extern bool RemoveWindowSubclass(nint hwnd, WindowProc proc, nuint id);
    [DllImport("comctl32.dll")] private static extern nint DefSubclassProc(nint hwnd, uint msg, nuint wp, nint lp);
    [DllImport("shell32.dll", ExactSpelling = true)] private static extern bool Shell_NotifyIconW(uint msg, ref Notification data);
    [DllImport("user32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)] private static extern uint RegisterWindowMessageW(string text);
    [DllImport("user32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)] private static extern nint LoadImageW(nint instance, string path, uint type, int width, int height, uint flags);
    [DllImport("user32.dll")] private static extern int GetSystemMetrics(int index);
    [DllImport("user32.dll")] private static extern bool DestroyIcon(nint icon);
    [DllImport("user32.dll")] private static extern nint CreatePopupMenu();
    [DllImport("user32.dll")] private static extern bool DestroyMenu(nint menu);
    [DllImport("user32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)] private static extern bool AppendMenuW(nint menu, uint flags, nuint command, string text);
    [DllImport("user32.dll")] private static extern bool GetCursorPos(out Point point);
    [DllImport("user32.dll")] private static extern bool SetForegroundWindow(nint hwnd);
    [DllImport("user32.dll")] private static extern uint TrackPopupMenuEx(nint menu, uint flags, int x, int y, nint hwnd, nint options);
    [DllImport("user32.dll", ExactSpelling = true)] private static extern bool PostMessageW(nint hwnd, uint msg, nuint wp, nint lp);
}
