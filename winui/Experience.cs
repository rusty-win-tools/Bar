using System.Runtime.InteropServices;
using System.Text.Json;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Windows.System;

namespace RustyPreview;

public sealed partial class MainWindow
{
    private sealed record TaskWindow(string Title, string Id, bool Minimized, bool Active, string Display);
    private sealed record AppGroup(string Name, string? Path, string Icon, bool Pinned, TaskWindow[] Windows, bool Active);
    private sealed record MonitorInfo(string Id, string Name, int Dpi, int[] Bounds, bool Primary);
    private sealed record Layout(string Edge, string Size, bool Titles, bool Stretch, string? Display,
        bool Only_here, bool Twelve_hour, bool Seconds, bool Retract, bool Light, int Accent);
    private sealed record Position(int X, int Y, int Width, int Height, int Thickness, bool Vertical);
    private sealed record Profile(string Name, Layout Appearance);
    private sealed record BarSlot(string Kind, double Start, double Length, int Index, int Hidden);
    private sealed record BarData(int Engine, AppGroup[] Groups, MonitorInfo[] Displays, Layout Layout,
        Position Placement, Position Rail, bool Fullscreen, string[] Accents,
        Profile[] Profiles, string? Active, bool Modified, string Display, BarSlot[] Slots, string? Warning);

    private static readonly JsonSerializerOptions BarJson = new() { PropertyNameCaseInsensitive = true };
    private BarData? bar;
    private Window? strip;
    private string? stripState, taskState, taskScope, displayState;
    private TextBlock? clock, clockDetail;
    private Button? clockButton;
    private readonly DispatcherTimer timer = new() { Interval = TimeSpan.FromMilliseconds(200) };
    private bool reading, reviewingPin, writing, focused = true;
    private long lastScan;
    private readonly TextBox search = new() { PlaceholderText = "Search apps and window titles", MaxLength = 256 };
    private readonly Button allTasks = new() { Content = "All apps", Visibility = Visibility.Collapsed };
    private readonly StackPanel tasks = Column();
    private readonly StackPanel pins = Column();
    private readonly StackPanel pinEditor = Column();
    private readonly ScrollViewer pinView = new();
    private readonly ScrollViewer layoutView = new();
    private readonly TextBlock status = Hint("Reading the task list…");
    private readonly Button toggle = new() { Content = "Show floating bar" };

    [DllImport("user32.dll")]
    private static extern bool AllowSetForegroundWindow(int processId);

    private static StackPanel Column(params UIElement[] children)
    {
        var panel = new StackPanel { Spacing = 10 };
        foreach (var child in children) panel.Children.Add(child);
        return panel;
    }

    private static StackPanel Line(params UIElement[] children)
    {
        var panel = Column(children);
        panel.Orientation = Orientation.Horizontal;
        return panel;
    }

    private static TextBlock Wrap(string text) => new() { Text = text, TextWrapping = TextWrapping.Wrap };

    private static TextBlock Hint(string text)
    {
        var hint = Caption(text);
        hint.TextWrapping = TextWrapping.Wrap;
        hint.TextTrimming = TextTrimming.None;
        return hint;
    }

    private static StackPanel Lines(params UIElement[] children)
    {
        var panel = Column(children);
        panel.Spacing = 3;
        return panel;
    }

    private Button TaskCommand(string glyph, string name, Func<Task> action)
    {
        var button = IconButton(glyph, name);
        button.Click += async (_, _) => await GuardAsync(action);
        return button;
    }

    private void BuildPages()
    {
        CanClosePreviewAsync = async () =>
        {
            if (reviewingPin || writing)
            {
                Notify("Wait for the current operation to finish before closing.");
                return false;
            }
            if (strip == null && pinEditor.Children.Count == 0 && !layoutDirty && !profileDirty && bar?.Warning == null)
                return true;
            return await ConfirmAsync("Exit Bar?", "The floating bar will close and unsaved or session-only edits will be discarded. Your other windows stay open.", "Exit Bar");
        };
        ReceivePathsAsync = inputs => PreviewPin(inputs);
        AcceptPins(Root);
        AutomationProperties.SetName(search, "Search tasks");
        ToolTipService.SetToolTip(search, "Search windows and pins (Ctrl+F)");
        allTasks.Click += (_, _) => FindTask();
        search.TextChanged += (_, _) => DrawTasks();
        search.PreviewKeyDown += SearchKey;
        toggle.Click += async (_, _) => await GuardAsync(ToggleStrip);
        Activated += (_, e) => focused = e.WindowActivationState != WindowActivationState.Deactivated;
        timer.Tick += async (_, _) => await GuardAsync(async () =>
        {
            if (bar == null || (strip == null && (!focused || hostIndex != 0))) return;
            if (strip != null)
            {
                UpdateClock(bar);
                UpdatePlacement(bar);
            }
            long now = Environment.TickCount64;
            if (reading || menuCount > 0 || dragging != null || hostDialog || hostCheckingClose ||
                hostReceivingInputs || reviewingPin || writing || now - lastScan < 600) return;
            lastScan = now;
            reading = true;
            try { await Refresh(true); }
            finally { reading = false; }
        });
        timer.Start();
        var taskView = new Grid { RowSpacing = 12 };
        taskView.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        taskView.RowDefinitions.Add(new RowDefinition());
        var taskList = new ScrollViewer { Content = tasks };
        AutomationProperties.SetName(taskList, "Windows and pins");
        Grid.SetRow(taskList, 1);
        taskView.Children.Add(Column(Row(new FontIcon { Glyph = "\uE721", FontSize = 16 }, search, allTasks), status));
        taskView.Children.Add(taskList);
        AddPage("Tasks", "\uE8A6", taskView,
            () => Refresh(), RustyUi.Toolbar(ActionButton("Refresh", () => Refresh()), toggle));
        pinView.Content = Column(pinEditor, pins);
        layoutView.Content = layoutEditor;
        AddPage("Pins", "\uE718", pinView, () => Refresh(),
            ActionButton("Choose app…", () => PreviewPin(null), true));
        AddPage("Layouts", "\uE7F8", layoutView, () => Refresh(),
            RustyUi.Toolbar(ActionButton("Refresh displays", () => Refresh()),
                ActionButton("Profiles", () => { GoTo(4); return Task.CompletedTask; })));
        BuildQuick();
        BuildProfiles();
        AddAccelerator(VirtualKey.F, VirtualKeyModifiers.Control, () => FindTask());
        AddAccelerator(VirtualKey.P, VirtualKeyModifiers.Control, () => GoTo(1));
        AddAccelerator(VirtualKey.L, VirtualKeyModifiers.Control, () => GoTo(4));
        AddAccelerator((VirtualKey)0xBC, VirtualKeyModifiers.Control, () => GoTo(2));
        AddAccelerator(VirtualKey.K, VirtualKeyModifiers.Control, () => GoTo(3));
        AddAccelerator(VirtualKey.Escape, VirtualKeyModifiers.None, async () => await GuardAsync(Back));
    }

    private async Task Refresh(bool automatic = false)
    {
        try
        {
            var data = await CallAsync(new { op = "refresh", host = Environment.ProcessId });
            ReadState(data, automatic);
        }
        catch
        {
            status.Text = "Bar could not refresh. Check the error and try again.";
            if (automatic) { strip?.Close(); bar = null; }
            throw;
        }
    }

    private void ReadState(JsonElement data, bool automatic)
    {
        bar = data.Deserialize<BarData>(BarJson) ?? throw new InvalidOperationException("Refresh Bar.");
        PruneIcons(bar.Groups);
        string signature = data.GetRawText();
        string displays = data.GetProperty("displays").GetRawText();
        bool changedDisplays = displayState != null && displayState != displays;
        displayState = displays;
        if (!automatic || (hostIndex == 0 && focused && taskState != signature && menuCount == 0 && !writing))
        {
            DrawTasks(true);
            taskState = signature;
        }
        if (!automatic) DrawPins();
        if (!automatic || changedDisplays)
        {
            if (!layoutDirty) DrawLayout(bar);
            if (!editingProfile) DrawProfiles(bar);
            if (changedDisplays && (layoutDirty || editingProfile))
                Notify("Connected displays changed. The editor keeps your draft; disconnected displays fall back to the primary.", InfoBarSeverity.Warning);
            if (bar.Warning != null) Notify(bar.Warning, InfoBarSeverity.Warning);
        }
        if (strip != null)
        {
            if (signature != stripState && menuCount == 0 && dragging == null)
            {
                DrawStrip(bar);
                stripState = signature;
            }
            UpdateClock(bar);
            UpdatePlacement(bar);
        }
    }

    private async Task Edit(object request, Action? saved = null)
    {
        if (writing) throw new InvalidOperationException("Wait for the current change to finish.");
        writing = true;
        pinView.IsEnabled = layoutView.IsEnabled = profileView.IsEnabled = false;
        try
        {
            var data = await CallAsync(request);
            saved?.Invoke();
            ReadState(data, false);
        }
        finally
        {
            writing = false;
            pinView.IsEnabled = layoutView.IsEnabled = profileView.IsEnabled = true;
        }
    }

    private async Task Act(TaskWindow window, string op)
    {
        if (hostDialog || hostCheckingClose || hostReceivingInputs || writing || reviewingPin) return;
        if (bar == null) throw new InvalidOperationException("Refresh the task list before switching windows.");
        if (op != "minimize") AllowSetForegroundWindow(bar.Engine);
        await CallAsync(new { op, id = window.Id, title = window.Title });
        if (op == "minimize") await Refresh();
    }

    private async Task Launch(AppGroup app)
    {
        if (hostCheckingClose || hostReceivingInputs || writing || reviewingPin) return;
        ShowPanel();
        if (!await ConfirmAsync("Open this pinned app?", $"{app.Name}\n{app.Path}\n\nThe app may open a new instance.", "Open")) return;
        await CallAsync(new { op = "launch", path = app.Path });
        Notify("Launch requested. Check Tasks when the app opens.", InfoBarSeverity.Success);
    }

    private void DrawTasks(bool retainSelection = false)
    {
        if (bar == null) return;
        string? keep = retainSelection && selectedAction >= 0 ? searchActions[selectedAction].key : null;
        tasks.Children.Clear();
        searchActions.Clear();
        selectedAction = -1;
        string[] words = search.Text.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries);
        bool Match(string value) => words.All(word => value.Contains(word, StringComparison.OrdinalIgnoreCase));
        allTasks.Visibility = ShowIf(taskScope != null);
        int windowCount = 0;
        foreach (var g in bar.Groups)
        {
            if (taskScope != null && (g.Path ?? g.Icon) != taskScope) continue;
            var windows = g.Windows.Where(w => Match($"{g.Name} {w.Title}")).ToArray();
            if (windows.Length == 0 && (g.Windows.Length != 0 || !Match(g.Name))) continue;
            windowCount += windows.Length;
            int count = g.Windows.Length;
            string countLabel = windows.Length == count ? $"{count} open" : $"{windows.Length} of {count} open";
            var title = Label(g.Name);
            ToolTipService.SetToolTip(title, g.Name);
            var header = Lines(title, Caption(count == 0 ? "Pinned  ·  Not open here" :
                $"{(g.Pinned ? "Pinned  ·  " : "")}{countLabel}{(g.Active ? "  ·  Active" : "")}"));
            FrameworkElement command = g.Pinned
                ? ActionButton(count == 0 ? "Open…" : "Open new…", () => Launch(g))
                : g.Path is string path ? ActionButton("Pin…", () => PreviewPin([path])) : Caption("Window only");
            if (command is Button action)
                AutomationProperties.SetName(action, $"{action.Content} {g.Name}");
            if (count == 0 && command is Button launch) searchActions.Add((g.Icon, launch, () => Launch(g)));
            var section = Lines(RustyUi.Inset(Row(TaskIcon(g), header, command)));
            section.ContextFlyout = AppMenu(g);
            foreach (var w in windows)
            {
                string verb = w.Minimized ? "Restore" : "Switch";
                var primary = ActionButton(verb, () => Act(w, "switch"));
                primary.MinWidth = 84;
                AutomationProperties.SetName(primary, $"{verb} · {w.Title} · {w.Display}");
                searchActions.Add((w.Id, primary, () => Act(w, "switch")));
                FrameworkElement minimize = w.Minimized ? new Grid { Width = 34 } :
                    TaskCommand("\uE921", $"Minimize · {w.Title}", () => Act(w, "minimize"));
                var window = RustyUi.Cells((RustyUi.Cell(w.Title), 2.8), (RustyUi.Cell(w.Display, muted: true), 1.2),
                    (RustyUi.Cell(w.Minimized ? "Minimized" : w.Active ? "Active" : "Open", muted: true), 1));
                var row = Row(new FontIcon { Glyph = "\uE8A6", FontSize = 14, Width = 22 }, window, RustyUi.Toolbar(primary, minimize));
                row.Padding = new(12, 2, 8, 2);
                section.Children.Add(row);
            }
            tasks.Children.Add(section);
        }
        status.Text = $"{tasks.Children.Count} apps  ·  {windowCount} windows  ·  {(bar.Layout.Only_here ? bar.Display : "All displays")}  ·  ↑ ↓ Choose   Enter Switch or open";
        if (keep != null && (selectedAction = searchActions.FindIndex(row => row.key == keep)) >= 0)
            MarkSearchAction(searchActions[selectedAction].button, true);
        if (tasks.Children.Count == 0)
        {
            bool filtered = words.Length > 0 || taskScope != null;
            tasks.Children.Add(filtered
                ? RustyUi.Empty("\uE721", "No matching tasks", "Try another app or window title, or show all apps.")
                : RustyUi.Empty("\uE8A6", "No windows or pins here", "Open an app on this display or add a pin to launch it from Bar."));
            tasks.Children.Add(filtered
                ? ActionButton("Show all apps", () => { FindTask(clear: true); return Task.CompletedTask; })
                : ActionButton("View pins", () => { GoTo(1); return Task.CompletedTask; }));
        }
    }

    private async Task PreviewPin(string[]? inputs)
    {
        if (reviewingPin || writing || pinEditor.Children.Count != 0)
            throw new InvalidOperationException("Finish reviewing the current pin before choosing a new app.");
        reviewingPin = true;
        JsonElement data;
        try
        {
            data = inputs == null ? await CallAsync(new { op = "pick", owner = Hwnd.ToInt64() })
                : await CallAsync(new { op = "inspect", inputs });
        }
        finally { reviewingPin = false; }
        if (data.ValueKind == JsonValueKind.Null) return;
        string path = data.GetProperty("path").ToString();
        string source = data.GetProperty("source").ToString();
        var name = new TextBox { Header = "Button name", Text = data.GetProperty("name").ToString(), MaxLength = 255 };
        var target = Wrap(source == path ? path : $"Shortcut: {source}\nOnly this executable will be pinned:\n{path}");
        target.IsTextSelectionEnabled = true;
        var preview = Card(Column(Heading("Review this desktop app"),
            RustyUi.Pair(Column(name, Hint("Only pin a trusted application. Saving its path won't open it.")),
                RustyUi.Inset(Lines(Caption("Executable"), target)), 634, .8),
            RustyUi.Toolbar(ActionButton("Pin app", async () =>
            {
                await Edit(new { op = "pin", name = name.Text, path }, pinEditor.Children.Clear);
                if (bar?.Warning == null) Notify("App pinned.", InfoBarSeverity.Success);
            }, true), ActionButton("Cancel", CancelPin))));
        pinEditor.Children.Clear();
        pinEditor.Children.Add(preview);
        ShowPanel();
        GoTo(1);
        DispatcherQueue.TryEnqueue(() => { name.Focus(FocusState.Keyboard); name.SelectAll(); });
    }

    private async Task CancelPin()
    {
        if (reviewingPin || writing) return;
        reviewingPin = true;
        try { await CallAsync(new { op = "cancelPin" }); pinEditor.Children.Clear(); }
        finally { reviewingPin = false; }
    }

    private void DrawPins()
    {
        if (bar == null) return;
        pins.Children.Clear();
        var ordered = bar.Groups.Where(group => group.Pinned).ToArray();
        pins.Children.Add(Hint($"{ordered.Length} of 128 pins  ·  Drag to reorder or use the arrows. Drop one local .exe or .lnk to review it."));
        if (ordered.Length == 0)
            pins.Children.Add(RustyUi.Empty("\uE718", "No pinned apps", "Choose a local app or pin a running app from Tasks. All layouts share this order."));
        for (int i = 0; i < ordered.Length; i++)
        {
            var pin = ordered[i];
            var up = TaskCommand("\uE74A", $"Move {pin.Name} up", () => Edit(new { op = "earlier", path = pin.Path }));
            var down = TaskCommand("\uE74B", $"Move {pin.Name} down", () => Edit(new { op = "later", path = pin.Path }));
            up.IsEnabled = i > 0;
            down.IsEnabled = i + 1 < ordered.Length;
            var open = ActionButton("Open…", () => Launch(pin));
            var unpin = ActionButton("Unpin…", async () =>
            {
                if (await ConfirmAsync("Remove pin?", $"Remove {pin.Name} from Bar? The app stays installed.", "Unpin"))
                    await Edit(new { op = "unpin", path = pin.Path });
            });
            AutomationProperties.SetName(open, $"Open {pin.Name}");
            AutomationProperties.SetName(unpin, $"Unpin {pin.Name}");
            var actions = RustyUi.Toolbar(open, up, down, unpin);
            actions.HorizontalAlignment = HorizontalAlignment.Right;
            actions.VerticalAlignment = VerticalAlignment.Center;
            var order = RustyUi.Cell((i + 1).ToString(), true, true);
            order.Width = 26;
            var name = Label(pin.Name);
            ToolTipService.SetToolTip(name, pin.Name);
            var identity = Row(Line(order, TaskIcon(pin)), Lines(name, RustyUi.Cell(pin.Path ?? "", muted: true)), new Grid());
            var item = Card(RustyUi.Pair(identity, actions, 605, 1.3));
            item.Padding = new(10, 7, 12, 7);
            AllowReorder(item, pin);
            pins.Children.Add(item);
        }
    }

    private async Task ToggleStrip()
    {
        if (writing || hostCheckingClose || hostClosing) return;
        if (strip != null) { strip.Close(); return; }
        await Refresh();
        if (hostClosing || hostCheckingClose || bar == null || strip != null) return;
        strip = new Window { Title = "Rusty Bar — Floating bar" };
        var presenter = OverlappedPresenter.Create();
        presenter.IsResizable = false;
        presenter.IsMinimizable = false;
        presenter.IsMaximizable = false;
        presenter.IsAlwaysOnTop = true;
        presenter.PreferredMinimumHeight = 1;
        presenter.PreferredMinimumWidth = 1;
        presenter.SetBorderAndTitleBar(false, false);
        strip.AppWindow.SetPresenter(presenter);
        strip.AppWindow.IsShownInSwitchers = false;
        strip.Closed += (_, _) =>
        {
            toggle.Content = "Show floating bar";
            strip = null;
            stripState = null;
            clock = clockDetail = null;
            clockButton = null;
            stripPosition = null;
            retracted = yielded = false;
            stripBody = null;
            menuCount = 0;
            dragging = null;
        };
        lastInside = Environment.TickCount64;
        DrawStrip(bar);
        stripState = taskState;
        UpdateClock(bar);
        if (!bar.Fullscreen) strip.AppWindow.Show(false);
        UpdatePlacement(bar);
        toggle.Content = "Hide floating bar";
    }

    partial void OnPreviewClosed()
    {
        timer.Stop();
        strip?.Close();
    }
}
