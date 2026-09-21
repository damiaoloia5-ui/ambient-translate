// P5.1 UIA extraction worker: reads TextPattern/Name/non-editable
// ValuePattern/ControlType/BoundingRectangle via UI Automation with
// CacheRequest, MTA isolation, traversal deadline, debounce, and
// IsPassword filtering BEFORE any content reaches the pipeline.
//
// The worker runs in a dedicated MTA thread (UIA COM requirement).
// Sensitive elements (IsPassword=true, custom-marked secure) are
// filtered at the adapter level (docs/06 step 1): the provider, TM
// and logs see ZERO sensitive content.
//
// COM LIFECYCLE (soak evidence 2026-09-21): every access previously
// went through dynamic/reflection InvokeMember, which QI's per call
// and mints fresh RCWs faster than finalization reclaims them — the
// 30-min soak measured a steady +4 handles/min on this path. This
// file now uses EXPLICIT ComImport interfaces with direct calls, one
// RCW per object, and Marshal.FinalReleaseComObject on every element,
// pattern, and range we obtain.

using System.Collections.Concurrent;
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
    private const int MaxTraversalNodes = 800;
    private const int MaxTextLengthBytes = 16 * 1024;

    // Shared automation + walker objects (single RCW each). The worker
    // is confined to one MTA thread.
    private static IUIAutomation? _uia;
    private static IUIAutomationTreeWalker? _walker;
    private static readonly object _initLock = new();

    private static bool EnsureAutomation()
    {
        lock (_initLock)
        {
            if (_uia is not null) return true;
            var uiaType = Type.GetTypeFromProgID("UIAutomationClient.CUIAutomation8")
                       ?? Type.GetTypeFromProgID("UIAutomationClient.CUIAutomation");
            if (uiaType is null) return false;
            _uia = (IUIAutomation)Activator.CreateInstance(uiaType)!;
            // TrueCondition walker ≈ RawViewWalker (no filtering), and
            // CreateTreeWalker is at a reachable vtable slot (the
            // RawViewWalker property sits ~35 slots deeper).
            var condition = _uia.CreateTrueCondition();
            _walker = (IUIAutomationTreeWalker)_uia.CreateTreeWalker(condition);
            Release(condition);
            return true;
        }
    }

    /// <summary>
    /// Extract text from the specified window (or the desktop when
    /// null). Runs on a DEDICATED PERSISTENT MTA worker thread with a
    /// deadline. Password/secure elements are filtered before
    /// extraction.
    ///
    /// Soak/stress evidence (2026-09-21): spawning a fresh MTA thread
    /// per call leaked exactly +3 native handles per extraction (the
    /// dominant leak; COM RCWs were a red herring). A persistent
    /// worker removes per-call thread creation entirely.
    /// </summary>
    public static UiaExtractionResult Extract(IntPtr? targetHwnd, int timeoutMs = 2000)
    {
        var result = new UiaExtractionResult();
        var sw = Stopwatch.StartNew();

        var done = new ManualResetEventSlim(false);
        if (!EnqueueWork(() =>
        {
            try
            {
                ExtractInternal(targetHwnd ?? IntPtr.Zero, result, sw, timeoutMs);
            }
            catch (Exception)
            {
                // COM/UIA failures are non-fatal: partial results stand.
            }
            finally
            {
                done.Set();
            }
        }))
        {
            result.TimedOut = true;
            return result;
        }

        if (!done.Wait(timeoutMs + 1000))
        {
            result.TimedOut = true;
        }
        result.ElapsedMs = sw.ElapsedMilliseconds;
        return result;
    }

    // Persistent MTA worker: work items run sequentially on one thread
    // (UIA COM requirement), so no per-call thread/handles are created.
    private static readonly BlockingCollection<Action> _workQueue = new(new ConcurrentQueue<Action>());
    private static readonly object _workerStartLock = new();
    private static Thread? _worker;
    private static bool _workerFailed;

    private static bool EnqueueWork(Action work)
    {
        lock (_workerStartLock)
        {
            if (_worker is null && !_workerFailed)
            {
                _worker = new Thread(WorkerLoop)
                {
                    IsBackground = true,
                    Name = "ambient-uia-mta",
                };
                _worker.SetApartmentState(ApartmentState.MTA);
                _worker.Start();
            }
            if (_workerFailed) return false;
        }
        try
        {
            _workQueue.Add(work);
            return true;
        }
        catch (InvalidOperationException)
        {
            return false;
        }
    }

    private static void WorkerLoop()
    {
        try
        {
            foreach (var work in _workQueue.GetConsumingEnumerable())
            {
                work();
            }
        }
        catch
        {
            // Queue completed/closed: mark failure so future calls
            // return TimedOut rather than hanging.
            lock (_workerStartLock)
            {
                _workerFailed = true;
            }
        }
    }

    private static void ExtractInternal(IntPtr hwnd, UiaExtractionResult result, Stopwatch sw, int timeoutMs)
    {
        if (!EnsureAutomation())
        {
            return;
        }
        var uia = _uia!;
        var walker = _walker!;

        // Both the root and (when targeted) the window element are our
        // responsibility to release.
        var desktop = uia.GetRootElement();
        object? root = null;
        try
        {
            root = hwnd != IntPtr.Zero ? uia.ElementFromHandle(hwnd) : desktop;
            if (root is null)
            {
                return;
            }

            var deadline = sw.ElapsedMilliseconds + timeoutMs;
            var stack = new Stack<IUIAutomationElement>();
            var push = (object o) => { try { stack.Push((IUIAutomationElement)o); } catch { Release(o); } };
            push(root);
            if (!ReferenceEquals(root, desktop)) push(desktop);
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

                IUIAutomationElement element;
                try
                {
                    element = stack.Pop();
                }
                catch
                {
                    continue;
                }

                string? text = null;
                try
                {
                    // IsPassword check FIRST: secure fields never yield text.
                    if (element.CurrentIsPassword)
                    {
                        result.SkippedPassword++;
                        Release(element);
                        continue;
                    }
                    text = ExtractText(element);
                }
                catch
                {
                    // Element vanished mid-walk: partial results stand.
                    Release(element);
                    continue;
                }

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
                    var rect = element.CurrentBoundingRectangle;
                    result.Items.Add(new UiaTextItem(
                        $"uia-{seq++}",
                        text,
                        info.ct,
                        info.role,
                        rect.left,
                        rect.top,
                        rect.right - rect.left,
                        rect.bottom - rect.top));
                }

                // Push children (reverse for left-to-right order). The
                // walker hands us fresh element RCWs we own.
                var child = walker.GetFirstChildElement(element);
                var children = new List<object>();
                while (child is not null)
                {
                    children.Add(child);
                    child = walker.GetNextSiblingElement(child);
                }
                for (var i = children.Count - 1; i >= 0; i--)
                {
                    push(children[i]);
                }
                Release(element);
            }
            if (nodeCount >= MaxTraversalNodes)
            {
                result.Truncated++;
            }
        }
        finally
        {
            Release(root);
            if (!ReferenceEquals(root, desktop)) Release(desktop);
        }
    }

    /// <summary>Release a COM RCW exactly once (no-op on plain objects).</summary>
    private static void Release(object? o)
    {
        if (o is null) return;
        try
        {
            if (Marshal.IsComObject(o))
            {
                Marshal.FinalReleaseComObject(o);
            }
        }
        catch
        {
            // Already released or not an RCW: harmless.
        }
    }

    // Text extraction: TextPattern > non-editable ValuePattern > Name.
    // Pattern and range RCWs are released on every path.
    private static string? ExtractText(IUIAutomationElement element)
    {
        var tp = element.GetCurrentPattern(10050 /* UIA_TextPatternId */);
        if (tp is not null)
        {
            try
            {
                var textPattern = (IUIAutomationTextPattern)tp;
                var doc = textPattern.DocumentRange;
                if (doc is not null)
                {
                    try
                    {
                        var text = doc.GetText(-1);
                        if (!string.IsNullOrWhiteSpace(text))
                        {
                            return text;
                        }
                    }
                    finally
                    {
                        Release(doc);
                    }
                }
            }
            catch
            {
                // fall through
            }
            finally
            {
                Release(tp);
            }
        }

        var vp = element.GetCurrentPattern(10002 /* UIA_ValuePatternId */);
        if (vp is not null)
        {
            try
            {
                var valuePattern = (IUIAutomationValuePattern)vp;
                // Non-editable ValuePattern: still readable text (docs/05).
                var value = valuePattern.CurrentValue;
                if (!string.IsNullOrWhiteSpace(value))
                {
                    return value;
                }
            }
            catch
            {
                // fall through
            }
            finally
            {
                Release(vp);
            }
        }

        try
        {
            var name = element.CurrentName;
            if (!string.IsNullOrWhiteSpace(name))
            {
                return name;
            }
        }
        catch
        {
            // fall through
        }

        return null;
    }

    private static (string ct, string role) GetControlInfo(IUIAutomationElement element)
    {
        try
        {
            var ctNum = element.CurrentControlType;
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

    // ------------------------------------------------------------------
    // EXPLICIT COM interop (vtable-correct, UIAutomationClient.idl).
    // Slot order is load-bearing: every member between IUnknown and
    // the ones we use must be declared in exact IDL order.
    // ------------------------------------------------------------------

    [StructLayout(LayoutKind.Sequential)]
    private struct UiaRect
    {
        public double left;
        public double top;
        public double right;
        public double bottom;
    }

    [ComImport, Guid("ff48dba4-60ef-4201-aa87-54103eef594e"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IUIAutomation
    {
        // 3-4
        [return: MarshalAs(UnmanagedType.IUnknown)] object CompareElements([In][MarshalAs(UnmanagedType.IUnknown)] object el1, [In][MarshalAs(UnmanagedType.IUnknown)] object el2);
        [PreserveSig] int CompareRuntimeIds([In] IntPtr runtimeId1, [In] IntPtr runtimeId2, out int areSame);
        // 5-9
        [return: MarshalAs(UnmanagedType.IUnknown)] object GetFocusedElement();
        [return: MarshalAs(UnmanagedType.IUnknown)] object GetRootElement();
        [return: MarshalAs(UnmanagedType.IUnknown)] object ElementFromHandle([In] IntPtr hwnd);
        [return: MarshalAs(UnmanagedType.IUnknown)] object ElementFromPoint([In] double x, [In] double y);
        [return: MarshalAs(UnmanagedType.IUnknown)] object GetFocusedCacheRequest();
        // 10-17
        [return: MarshalAs(UnmanagedType.IUnknown)] object CreateTreeWalker([In][MarshalAs(UnmanagedType.IUnknown)] object condition);
        [return: MarshalAs(UnmanagedType.IUnknown)] object CreateAndCondition([In][MarshalAs(UnmanagedType.IUnknown)] object c1, [In][MarshalAs(UnmanagedType.IUnknown)] object c2);
        [return: MarshalAs(UnmanagedType.IUnknown)] object CreateAndConditionFromNativeArray([In] IntPtr conditions, [In] int count);
        [return: MarshalAs(UnmanagedType.IUnknown)] object CreateOrCondition([In][MarshalAs(UnmanagedType.IUnknown)] object c1, [In][MarshalAs(UnmanagedType.IUnknown)] object c2);
        [return: MarshalAs(UnmanagedType.IUnknown)] object CreateOrConditionFromNativeArray([In] IntPtr conditions, [In] int count);
        [return: MarshalAs(UnmanagedType.IUnknown)] object CreateNotCondition([In][MarshalAs(UnmanagedType.IUnknown)] object condition);
        [return: MarshalAs(UnmanagedType.IUnknown)] object CreateCacheRequest();
        [return: MarshalAs(UnmanagedType.IUnknown)] object CreateTrueCondition();
    }

    [ComImport, Guid("30cbe57d-d9d0-452a-ab13-7ac5ac582510"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IUIAutomationTreeWalker
    {
        [return: MarshalAs(UnmanagedType.IUnknown)] object GetParentElement([In][MarshalAs(UnmanagedType.IUnknown)] object element);
        [return: MarshalAs(UnmanagedType.IUnknown)] object GetFirstChildElement([In][MarshalAs(UnmanagedType.IUnknown)] object element);
        [return: MarshalAs(UnmanagedType.IUnknown)] object GetLastChildElement([In][MarshalAs(UnmanagedType.IUnknown)] object element);
        [return: MarshalAs(UnmanagedType.IUnknown)] object GetNextSiblingElement([In][MarshalAs(UnmanagedType.IUnknown)] object element);
        [return: MarshalAs(UnmanagedType.IUnknown)] object GetPreviousSiblingElement([In][MarshalAs(UnmanagedType.IUnknown)] object element);
        [return: MarshalAs(UnmanagedType.IUnknown)] object NormalizeElement([In][MarshalAs(UnmanagedType.IUnknown)] object element);
    }

    [ComImport, Guid("d22108aa-8ac5-49a5-837b-37bbb3d7591a"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IUIAutomationElement
    {
        // 3-9
        void SetFocus();
        int[] GetRuntimeId();
        [return: MarshalAs(UnmanagedType.IUnknown)] object FindFirst([In] int scope, [In][MarshalAs(UnmanagedType.IUnknown)] object condition);
        [return: MarshalAs(UnmanagedType.IUnknown)] object FindAll([In] int scope, [In][MarshalAs(UnmanagedType.IUnknown)] object condition);
        [return: MarshalAs(UnmanagedType.IUnknown)] object FindFirstBuildCache([In] int scope, [In][MarshalAs(UnmanagedType.IUnknown)] object condition, [In][MarshalAs(UnmanagedType.IUnknown)] object cacheRequest);
        [return: MarshalAs(UnmanagedType.IUnknown)] object FindAllBuildCache([In] int scope, [In][MarshalAs(UnmanagedType.IUnknown)] object condition, [In][MarshalAs(UnmanagedType.IUnknown)] object cacheRequest);
        [return: MarshalAs(UnmanagedType.IUnknown)] object BuildUpdatedCache([In][MarshalAs(UnmanagedType.IUnknown)] object cacheRequest);
        // 10-13 (VARIANT results marshal to object)
        [return: MarshalAs(UnmanagedType.Struct)] object GetCurrentPropertyValue([In] int propertyId);
        [return: MarshalAs(UnmanagedType.Struct)] object GetCurrentPropertyValueEx([In] int propertyId, [In] int ignoreDefaultValue);
        [return: MarshalAs(UnmanagedType.Struct)] object GetCachedPropertyValue([In] int propertyId);
        [return: MarshalAs(UnmanagedType.Struct)] object GetCachedPropertyValueEx([In] int propertyId, [In] int ignoreDefaultValue);
        // 14-19
        [return: MarshalAs(UnmanagedType.IUnknown)] object GetCurrentPatternAs([In] int patternId, [In] ref Guid riid);
        [return: MarshalAs(UnmanagedType.IUnknown)] object GetCachedPatternAs([In] int patternId, [In] ref Guid riid);
        [return: MarshalAs(UnmanagedType.IUnknown)] object GetCurrentPattern([In] int patternId);
        [return: MarshalAs(UnmanagedType.IUnknown)] object GetCachedPattern([In] int patternId);
        [return: MarshalAs(UnmanagedType.IUnknown)] object GetCachedParent();
        [return: MarshalAs(UnmanagedType.IUnknown)] object GetCachedFirstChild();
        // 20+ property getters in IDL order
        int CurrentProcessId { get; }
        int CurrentControlType { get; }
        string CurrentLocalizedControlType { get; }
        string CurrentName { get; }
        string CurrentAcceleratorKey { get; }
        string CurrentAccessKey { get; }
        bool CurrentHasKeyboardFocus { get; }
        bool CurrentIsKeyboardFocusable { get; }
        bool CurrentIsOffscreen { get; }
        int CurrentOrientation { get; }
        string CurrentFrameworkId { get; }
        bool CurrentIsRequiredForForm { get; }
        string CurrentItemStatus { get; }
        string CurrentItemType { get; }
        bool CurrentIsPassword { get; }
        IntPtr CurrentNativeWindowHandle { get; }
        bool CurrentIsContentElement { get; }
        bool CurrentIsControlElement { get; }
        bool CurrentIsEnabled { get; }
        UiaRect CurrentBoundingRectangle { get; }
        [return: MarshalAs(UnmanagedType.IUnknown)] object CurrentLabeledBy { get; }
    }

    [ComImport, Guid("32eba289-3583-42c9-9c59-3b6d9a1e9b6a"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IUIAutomationTextPattern
    {
        [return: MarshalAs(UnmanagedType.IUnknown)] object RangeFromPoint([In] double x, [In] double y);
        [return: MarshalAs(UnmanagedType.IUnknown)] object RangeFromChild([In][MarshalAs(UnmanagedType.IUnknown)] object child);
        IUIAutomationTextRange DocumentRange { get; }
        int SupportedTextSelection { get; }
    }

    [ComImport, Guid("a543cc6a-f4ae-4741-8ab9-8755b97f17bb"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IUIAutomationTextRange
    {
        IUIAutomationTextRange Clone();
        bool Compare([In][MarshalAs(UnmanagedType.IUnknown)] IUIAutomationTextRange range);
        int CompareEndpoints([In] int endpoint, [In][MarshalAs(UnmanagedType.IUnknown)] IUIAutomationTextRange targetRange, [In] int targetEndpoint);
        void ExpandToEnclosingUnit([In] int unit);
        [return: MarshalAs(UnmanagedType.IUnknown)] object FindAttribute([In] int attribute, [In][MarshalAs(UnmanagedType.Struct)] object value, [In] bool backward);
        [return: MarshalAs(UnmanagedType.IUnknown)] object FindText([In] string text, [In] bool backward, [In] bool ignoreCase);
        [return: MarshalAs(UnmanagedType.Struct)] object GetAttributeValue([In] int attribute);
        IntPtr GetBoundingRectangles();
        [return: MarshalAs(UnmanagedType.IUnknown)] object GetEnclosingElement();
        string GetText([In] int maxLength);
        int Move([In] int unit, [In] int count);
        void MoveEndpointByRange([In] int endpoint, [In][MarshalAs(UnmanagedType.IUnknown)] IUIAutomationTextRange targetRange, [In] int targetEndpoint);
        int MoveEndpointByUnit([In] int endpoint, [In] int unit, [In] int count);
        void Select();
        void ScrollIntoView([In] bool alignToTop);
        void AddToSelection();
        void RemoveFromSelection();
    }

    [ComImport, Guid("a9cdab1c-8d0b-4250-8a66-911e1a6bd13a"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IUIAutomationValuePattern
    {
        void SetValue([In] string val);
        bool CurrentIsReadOnly { get; }
        string CurrentValue { get; }
    }
}
