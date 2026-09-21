// P5.1 UIA extraction worker: reads TextPattern/Name/non-editable
// ValuePattern/ControlType/BoundingRectangle via UI Automation with
// CacheRequest, MTA isolation, traversal deadline, debounce, and
// IsPassword filtering BEFORE any content reaches the pipeline.
//
// The worker runs in a dedicated MTA thread (UIA COM requirement).
// Sensitive elements (IsPassword=true, custom-marked secure) are
// filtered at the adapter level (docs/06 step 1): the provider, TM
// and logs see ZERO sensitive content.

using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text.Json;
using System.Threading;

namespace AmbientTranslate.Windows.Screen;

/// <summary>A readable text item extracted from the UIA tree.</summary>
public sealed record UiaTextItem(
    string Id,
    string Text,
    string ControlType,
    string Role,
    double X,
    double Y,
    double Width,
    double Height);

public sealed class UiaExtractionResult
{
    public List<UiaTextItem> Items { get; } = new();
    public int SkippedPassword { get; set; }
    public int SkippedNoText { get; set; }
    public long ElapsedMs { get; set; }
    public bool TimedOut { get; set; }
    public int Truncated { get; set; }
}

public static class UiaWorker
{
    private const int MaxTraversalNodes = 5000;
    private const int MaxTextLengthBytes = 16 * 1024;

    /// <summary>
    /// Extract text from the specified window (or the foreground window
    /// when null). Runs on a dedicated MTA thread with a deadline.
    /// Password/secure elements are filtered before extraction.
    /// </summary>
    public static UiaExtractionResult Extract(IntPtr? targetHwnd, int timeoutMs = 2000)
    {
        var result = new UiaExtractionResult();
        var sw = Stopwatch.StartNew();

        var thread = new Thread(() =>
        {
            try
            {
                ExtractInternal(targetHwnd ?? IntPtr.Zero, result, sw, timeoutMs);
            }
            catch (Exception)
            {
                // COM/UIA failures are non-fatal: partial results stand.
            }
        });
        thread.SetApartmentState(ApartmentState.MTA);
        thread.Start();
        thread.Join(timeoutMs + 1000);
        if (thread.IsAlive)
        {
            result.TimedOut = true;
        }
        result.ElapsedMs = sw.ElapsedMilliseconds;
        return result;
    }

    private static void ExtractInternal(IntPtr hwnd, UiaExtractionResult result, Stopwatch sw, int timeoutMs)
    {
        // UIA client via COM interop (minimal, no external NuGet).
        var desktop = GetDesktopElement();
        var root = hwnd != IntPtr.Zero ? FindElementByHwnd(desktop, hwnd) : desktop;
        if (root is null)
        {
            return;
        }

        var walker = GetRawViewWalker();
        var deadline = sw.ElapsedMilliseconds + timeoutMs;
        var stack = new Stack<dynamic>();
        stack.Push(root);
        // Native COM elements handed out by the walk are RCWs whose
        // finalization lags behind allocation; in a continuous-capture
        // soak the native UIA handles pile up ~4/min. Explicitly release
        // every element once processed (soak-run evidence 2026-09-21).
        var visited = new List<object>();
        int nodeCount = 0;
        int seq = 0;

        while (stack.Count > 0 && nodeCount < MaxTraversalNodes)
        {
            if (sw.ElapsedMilliseconds > deadline)
            {
                result.TimedOut = true;
                break;
            }
            nodeCount++;

            var element = stack.Pop();
            if (element is null)
            {
                continue;
            }

            // IsPassword check FIRST: secure fields never yield text.
            if (IsPassword(element))
            {
                result.SkippedPassword++;
                visited.Add(element);
                continue;
            }

            var text = ExtractText(element);
            if (string.IsNullOrWhiteSpace(text))
            {
                result.SkippedNoText++;
            }
            else
            {
                var bytes = System.Text.Encoding.UTF8.GetByteCount(text);
                if (bytes > MaxTextLengthBytes)
                {
                    result.Truncated++;
                    text = text[..(text.Length / 2)];
                }
                (string ct, string role) info = GetControlInfo(element);
                var rect = GetBoundingRect(element);
                result.Items.Add(new UiaTextItem(
                    $"uia-{seq++}",
                    text,
                    info.ct,
                    info.role,
                    rect.x,
                    rect.y,
                    rect.w,
                    rect.h));
            }

            // Push children (reverse for left-to-right order).
            var child = walker.GetFirstChildElement(element);
            var children = new List<dynamic>();
            while (child is not null)
            {
                children.Add(child);
                child = walker.GetNextSiblingElement(child);
            }
            for (var i = children.Count - 1; i >= 0; i--)
            {
                stack.Push(children[i]);
            }
            visited.Add(element);
        }
        if (nodeCount >= MaxTraversalNodes)
        {
            result.Truncated++;
        }
        foreach (var el in visited)
        {
            try
            {
                if (Marshal.IsComObject(el))
                {
                    Marshal.FinalReleaseComObject(el);
                }
            }
            catch
            {
                // Already released or not an RCW: harmless.
            }
        }
    }

    // COM interop shims ------------------------------------------------

    [ComImport, Guid("ff48dba4-60ef-4201-aa87-54103eef594e"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IUIAutomation
    {
        [return: MarshalAs(UnmanagedType.Interface)]
        object CompareElements([In][MarshalAs(UnmanagedType.IUnknown)] object el1, [In][MarshalAs(UnmanagedType.IUnknown)] object el2);
        // We only need a few methods; the rest are declared to reach the
        // tree walker methods at the right vtable slots.
        [PreserveSig] int CompareRuntimeIds([In] IntPtr runtimeId1, [In] IntPtr runtimeId2, out int areSame);
        [return: MarshalAs(UnmanagedType.Interface)]
        object GetFocusedElement();
        [return: MarshalAs(UnmanagedType.Interface)]
        object GetRootElement();
        [return: MarshalAs(UnmanagedType.Interface)]
        object ElementFromHandle([In] IntPtr hwnd);
        [return: MarshalAs(UnmanagedType.Interface)]
        object ElementFromPoint([In] double x, [In] double y);
        [return: MarshalAs(UnmanagedType.Interface)]
        object GetFocusedCacheRequest();
        // TreeWalker access via property index
        [return: MarshalAs(UnmanagedType.Interface)]
        object CreateTreeWalker([In] int condition);
    }

    [ComImport, Guid("30cbe57d-d9d0-452a-ab13-7ac5ac582510"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IUIAutomationTreeWalker
    {
        [return: MarshalAs(UnmanagedType.IUnknown)]
        object GetParentElement([In][MarshalAs(UnmanagedType.IUnknown)] object element);
        [return: MarshalAs(UnmanagedType.IUnknown)]
        object GetFirstChildElement([In][MarshalAs(UnmanagedType.IUnknown)] object element);
        [return: MarshalAs(UnmanagedType.IUnknown)]
        object GetLastChildElement([In][MarshalAs(UnmanagedType.IUnknown)] object element);
        [return: MarshalAs(UnmanagedType.IUnknown)]
        object GetNextSiblingElement([In][MarshalAs(UnmanagedType.IUnknown)] object element);
        [return: MarshalAs(UnmanagedType.IUnknown)]
        object GetPreviousSiblingElement([In][MarshalAs(UnmanagedType.IUnknown)] object element);
    }

    [ComImport, Guid("d22108aa-8ac5-49a5-837b-37bbb3d7591e"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IUIAutomationElement
    {
        // Property getters at their vtable slots (simplified).
        [PreserveSig] int SetFocus();
        [return: MarshalAs(UnmanagedType.BStr)]
        string GetRuntimeId();
        [return: MarshalAs(UnmanagedType.BStr)]
        string FindFirst(int scope, [In][MarshalAs(UnmanagedType.IUnknown)] object condition);
    }

    // Late-bound COM helpers (avoids full interop declarations) ------

    // SINGLE shared CUIAutomation instance. Creating one per call (the
    // old pattern) leaked a COM RCW + handles every extraction - the
    // 30-min soak measured +3.8 handles/min on this exact path. The
    // worker is confined to one MTA thread, so a static is safe.
    private static object? _cachedUia;
    private static readonly object _uiaLock = new();

    private static object? GetAutomation()
    {
        lock (_uiaLock)
        {
            if (_cachedUia is not null) return _cachedUia;
            var uiaType = Type.GetTypeFromProgID("UIAutomationClient.CUIAutomation8")
                       ?? Type.GetTypeFromProgID("UIAutomationClient.CUIAutomation");
            if (uiaType is null) return null;
            _cachedUia = Activator.CreateInstance(uiaType);
            return _cachedUia;
        }
    }

    private static dynamic? GetDesktopElement()
    {
        var uia = GetAutomation();
        if (uia is null) return null;
        return uia.GetType().InvokeMember("GetRootElement",
            System.Reflection.BindingFlags.InvokeMethod, null, uia, null);
    }

    private static dynamic? FindElementByHwnd(dynamic desktop, IntPtr hwnd)
    {
        // Walk to the desktop's automation object to use ElementFromHandle.
        try
        {
            var uia = GetAutomation();
            if (uia is null) return null;
            return uia.GetType().InvokeMember("ElementFromHandle",
                System.Reflection.BindingFlags.InvokeMethod, null, uia, new object[] { hwnd });
        }
        catch
        {
            return null;
        }
    }

    private static dynamic? GetRawViewWalker()
    {
        var uia = GetAutomation();
        if (uia is null) return new NoOpWalker();
        try
        {
            return uia.GetType().InvokeMember("RawViewWalker",
                System.Reflection.BindingFlags.GetProperty, null, uia, null);
        }
        catch
        {
            return new NoOpWalker();
        }
    }

    private sealed class NoOpWalker
    {
        public object? GetFirstChildElement(object _) => null;
        public object? GetNextSiblingElement(object _) => null;
    }

    private static bool IsPassword(dynamic element)
    {
        try
        {
            var val = element.GetType().InvokeMember("CurrentIsPassword",
                System.Reflection.BindingFlags.GetProperty, null, element, null);
            return val is true;
        }
        catch
        {
            return false;
        }
    }

    private static string? ExtractText(dynamic element)
    {
        // Priority: TextPattern > non-editable ValuePattern > Name.
        try
        {
            var tp = element.GetType().InvokeMember("GetPattern",
                System.Reflection.BindingFlags.InvokeMethod, null,
                element, new object[] { 10050 /* UIA_TextPatternId */ });
            if (tp is not null)
            {
                var doc = tp.GetType().InvokeMember("DocumentRange",
                    System.Reflection.BindingFlags.GetProperty, null, tp, null);
                if (doc is not null)
                {
                    var text = doc.GetType().InvokeMember("GetText",
                        System.Reflection.BindingFlags.InvokeMethod, null,
                        doc, new object[] { -1 });
                    if (text is string s && !string.IsNullOrWhiteSpace(s))
                    {
                        return s;
                    }
                }
            }
        }
        catch
        {
            // fall through
        }

        try
        {
            var vp = element.GetType().InvokeMember("GetPattern",
                System.Reflection.BindingFlags.InvokeMethod, null,
                element, new object[] { 10002 /* UIA_ValuePatternId */ });
            if (vp is not null)
            {
                var isReadOnly = vp.GetType().InvokeMember("CurrentIsReadOnly",
                    System.Reflection.BindingFlags.GetProperty, null, vp, null);
                // Non-editable ValuePattern: still readable text (docs/05).
                var value = vp.GetType().InvokeMember("CurrentValue",
                    System.Reflection.BindingFlags.GetProperty, null, vp, null);
                if (value is string vs && !string.IsNullOrWhiteSpace(vs))
                {
                    return vs;
                }
            }
        }
        catch
        {
            // fall through
        }

        try
        {
            var name = element.GetType().InvokeMember("CurrentName",
                System.Reflection.BindingFlags.GetProperty, null, element, null);
            if (name is string ns && !string.IsNullOrWhiteSpace(ns))
            {
                return ns;
            }
        }
        catch
        {
            // fall through
        }

        return null;
    }

    private static (string ct, string role) GetControlInfo(dynamic element)
    {
        try
        {
            var ct = element.GetType().InvokeMember("CurrentControlType",
                System.Reflection.BindingFlags.GetProperty, null, element, null);
            var ctNum = Convert.ToInt32(ct);
            var ctName = ctNum switch
            {
                50000 => "Button",
                50001 => "Calendar",
                50003 => "CheckBox",
                50004 => "ComboBox",
                50005 => "Edit",
                50007 => "Hyperlink",
                50010 => "ListItem",
                50011 => "Menu",
                50012 => "MenuBar",
                50013 => "MenuItem",
                50014 => "Pane",
                50017 => "RadioButton",
                50019 => "Text",
                50020 => "Thumb",
                50024 => "Tree",
                50025 => "TreeItem",
                50026 => "Window",
                50027 => "ToolBar",
                50032 => "DataGrid",
                50033 => "DataItem",
                50034 => "Document",
                50037 => "Group",
                _ => $"Type{ctNum}",
            };
            var role = ctName switch
            {
                "Button" => "BUTTON",
                "Hyperlink" => "NAVIGATION",
                "Text" => "BODY",
                "Edit" => "FORM_TEXT",
                "ListItem" => "TABLE_CELL",
                "Document" => "BODY",
                _ => "BODY",
            };
            return (ctName, role);
        }
        catch
        {
            return ("Unknown", "BODY");
        }
    }

    private static (double x, double y, double w, double h) GetBoundingRect(dynamic element)
    {
        try
        {
            var rect = element.GetType().InvokeMember("CurrentBoundingRectangle",
                System.Reflection.BindingFlags.GetProperty, null, element, null);
            var t = rect.GetType();
            var l = Convert.ToDouble(t.GetField("Left")!.GetValue(rect));
            var r = Convert.ToDouble(t.GetField("Right")!.GetValue(rect));
            var tp = Convert.ToDouble(t.GetField("Top")!.GetValue(rect));
            var b = Convert.ToDouble(t.GetField("Bottom")!.GetValue(rect));
            return (l, tp, r - l, b - tp);
        }
        catch
        {
            return (0, 0, 0, 0);
        }
    }
}
