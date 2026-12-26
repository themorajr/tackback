// Stands in for Discord in e2e.ps1: opens a window of the class given as the
// first argument. With "splash" after it, a small fixed window comes first.
using System;
using System.Runtime.InteropServices;

static class FakeDiscord
{
    delegate IntPtr WindowProc(IntPtr window, uint message, IntPtr w, IntPtr l);

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct WindowClass
    {
        public uint Style;
        public WindowProc Proc;
        public int ClassExtra, WindowExtra;
        public IntPtr Instance, Icon, Cursor, Background;
        public string Menu, Name;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct Message
    {
        public IntPtr Window;
        public uint Id;
        public IntPtr W, L;
        public uint Time;
        public int X, Y;
    }

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern ushort RegisterClassW(ref WindowClass windowClass);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern IntPtr CreateWindowExW(uint exStyle, string className, string title, uint style,
        int x, int y, int width, int height, IntPtr parent, IntPtr menu, IntPtr instance, IntPtr param);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern IntPtr DefWindowProcW(IntPtr window, uint message, IntPtr w, IntPtr l);
    [DllImport("user32.dll")]
    static extern bool DestroyWindow(IntPtr window);
    [DllImport("user32.dll")]
    static extern IntPtr SetTimer(IntPtr window, IntPtr id, uint delay, IntPtr callback);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern int GetMessageW(out Message message, IntPtr window, uint first, uint last);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern IntPtr DispatchMessageW(ref Message message);

    const uint Visible = 0x10000000, Caption = 0x00C00000, MinimizeBox = 0x00020000;
    const uint OverlappedWindow = 0x00CF0000;
    const uint Timer = 0x0113;

    // A field, so the garbage collector leaves it alone.
    static readonly WindowProc Proc = DefWindowProcW;

    static IntPtr Open(string className, uint style, int x, int y, int width, int height)
    {
        return CreateWindowExW(0, className, "Discord", style | Visible, x, y, width, height,
            IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
    }

    static void Main(string[] args)
    {
        var windowClass = new WindowClass { Proc = Proc, Name = args[0] };
        RegisterClassW(ref windowClass);
        var splash = IntPtr.Zero;
        if (args.Length > 1)
        {
            splash = Open(args[0], Caption | MinimizeBox, 400, 200, 240, 200);
            SetTimer(splash, (IntPtr)1, 4000, IntPtr.Zero);
        }
        else
        {
            Open(args[0], OverlappedWindow, 200, 100, 600, 400);
        }
        Message message;
        while (GetMessageW(out message, IntPtr.Zero, 0, 0) > 0)
        {
            if (message.Id == Timer && message.Window == splash)
            {
                DestroyWindow(splash);
                Open(args[0], OverlappedWindow, 200, 100, 600, 400);
            }
            DispatchMessageW(ref message);
        }
    }
}
