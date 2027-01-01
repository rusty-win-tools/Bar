using System.Globalization;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.WindowsRuntime;
using System.Text.Json;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.ApplicationModel.DataTransfer;
using Windows.Graphics;
using Windows.System;

namespace RustyPreview;

public sealed partial class MainWindow
{
    [DllImport("user32.dll")] private static extern bool GetCursorPos(out PointInt32 position);
    [DllImport("user32.dll", EntryPoint = "PostMessageW")] private static extern bool PostMessage(nint hwnd, uint message, nuint wparam, nint lparam);
    private Position? stripPosition;
    private Border? stripBody;
    private bool retracted, yielded;
    private long lastInside;
    private int menuCount;
    private string? dragging;
    private readonly List<(string key, Button button, Func<Task> run)> searchActions = [];
    private int selectedAction = -1;
    private readonly Dictionary<string, Task<WriteableBitmap?>> taskIcons = [];

    private static SolidColorBrush AccentBrush(int index) => new(index switch
    {
        0 => Microsoft.UI.ColorHelper.FromArgb(255, 28, 191, 145),
        1 => Microsoft.UI.ColorHelper.FromArgb(255, 165, 130, 245),
        2 => Microsoft.UI.ColorHelper.FromArgb(255, 65, 147, 241),
        3 => Microsoft.UI.ColorHelper.FromArgb(255, 241, 155, 56),
        4 => Microsoft.UI.ColorHelper.FromArgb(255, 234, 103, 171),
        _ => Microsoft.UI.ColorHelper.FromArgb(255, 33, 172, 187)
    });

    private void UpdatePlacement(BarData data)
    {
        if (strip == null || stripBody == null) return;
        if (data.Fullscreen)
        {
            if (!yielded) strip.AppWindow.Hide();
            yielded = true;
            return;
        }
        long now = Environment.TickCount64;
        var visible = retracted ? data.Rail : data.Placement;
        if (yielded || !data.Layout.Retract || menuCount != 0 || dragging != null || hostDialog || reviewingPin || writing ||
            !GetCursorPos(out var point) || (point.X >= visible.X && point.Y >= visible.Y &&
                point.X < visible.X + visible.Width && point.Y < visible.Y + visible.Height)) lastInside = now;
        retracted = data.Layout.Retract && now - lastInside >= 1000;
        var next = retracted ? data.Rail : data.Placement;
        if (next != stripPosition)
        {
            stripBody.Child.Visibility = ShowIf(!retracted);
            stripBody.BorderThickness = new(retracted ? 3 : 1);
            strip.AppWindow.MoveAndResize(new RectInt32(next.X, next.Y, next.Width, next.Height));
            stripPosition = next;
        }
        if (yielded) strip.AppWindow.Show(false);
        yielded = false;
    }

    private void PruneIcons(AppGroup[] groups)
    {
        var keep = groups.Select(g => g.Icon).ToHashSet();
        foreach (string key in taskIcons.Keys.Where(k => !keep.Contains(k)).ToArray()) taskIcons.Remove(key);
    }

    private async Task<WriteableBitmap?> LoadIcon(string key)
    {
        var result = await CallAsync(new { op = "icon", key });
        if (result.ValueKind != JsonValueKind.String || result.GetBytesFromBase64() is not { Length: 4096 } bytes) return null;
        var bitmap = new WriteableBitmap(32, 32);
        using (var stream = bitmap.PixelBuffer.AsStream()) stream.Write(bytes);
        bitmap.Invalidate();
        return bitmap;
    }

    private Grid TaskIcon(AppGroup app)
    {
        var icon = new Grid { Width = 22, Height = 22 };
        var fallback = Label(StringInfo.GetNextTextElement(app.Name).ToUpperInvariant());
        fallback.HorizontalAlignment = HorizontalAlignment.Center;
        icon.Children.Add(fallback);
        icon.Loaded += async (_, _) => await GuardAsync(async () =>
        {
            if (icon.Children.Count == 0 || icon.Children[0] != fallback) return;
            if (!taskIcons.TryGetValue(app.Icon, out var pending)) taskIcons[app.Icon] = pending = LoadIcon(app.Icon);
            if (await pending is not { } bitmap || !icon.IsLoaded) return;
            icon.Children.Clear();
            icon.Children.Add(new Image { Source = bitmap, Width = 22, Height = 22 });
        });
        return icon;
    }

    private MenuFlyout StripMenu()
    {
        var menu = new MenuFlyout();
        menu.Opened += (_, _) => menuCount++;
        menu.Closed += (_, _) => { menuCount = Math.Max(0, menuCount - 1); lastInside = Environment.TickCount64; };
        return menu;
    }

    private void MenuCommand(MenuFlyout menu, string name, Func<Task> run)
    {
        var item = new MenuFlyoutItem { Text = name };
        item.Click += async (_, _) => await GuardAsync(run);
        menu.Items.Add(item);
    }

    private MenuFlyout AppMenu(AppGroup group)
    {
        var menu = StripMenu();
        if (group.Windows.Length > 1)
        {
            MenuCommand(menu, $"Find a window in {group.Name}…", () =>
            {
                FindTask(group);
                return Task.CompletedTask;
            });
            menu.Items.Add(new MenuFlyoutSeparator());
        }
        foreach (var w in group.Windows)
        {
            MenuCommand(menu, $"{(w.Minimized ? "Restore" : "Switch")} · {w.Title} · {w.Display}", () => Act(w, "switch"));
            if (!w.Minimized) MenuCommand(menu, $"Minimize · {w.Title}", () => Act(w, "minimize"));
        }
        if (group.Path != null && group.Windows.Length > 0) menu.Items.Add(new MenuFlyoutSeparator());
        if (group.Pinned)
        {
            MenuCommand(menu, "Open new…", () => Launch(group));
            MenuCommand(menu, "Unpin…", async () =>
            {
                ShowPanel();
                if (await ConfirmAsync("Remove pin?", $"Remove {group.Name} from Bar? The app stays installed.", "Unpin"))
                    await Edit(new { op = "unpin", path = group.Path });
            });
        }
        else if (group.Path != null) MenuCommand(menu, "Pin app…", () => PreviewPin([group.Path]));
        return menu;
    }

    private void AcceptPins(UIElement element)
    {
        element.AllowDrop = true;
        element.DragOver += (_, e) =>
        {
            if (!e.DataView.Contains(StandardDataFormats.StorageItems)) return;
            e.AcceptedOperation = DataPackageOperation.Copy;
            e.DragUIOverride.Caption = "Review app to pin";
            e.Handled = true;
        };
        element.Drop += async (_, e) =>
        {
            if (!e.DataView.Contains(StandardDataFormats.StorageItems)) return;
            e.Handled = true;
            var deferral = e.GetDeferral();
            try
            {
                await GuardAsync(async () =>
                {
                    ShowPanel();
                    var files = await e.DataView.GetStorageItemsAsync();
                    if (files.Count != 1) throw new InvalidOperationException("Drop one .exe or .lnk at a time.");
                    await PreviewPin(files.Select(file => file.Path).ToArray());
                });
            }
            finally { deferral.Complete(); }
        };
    }

    private void AllowReorder(UIElement element, AppGroup pin)
    {
        const string format = "RustyBar.Pin";
        element.CanDrag = true;
        element.AllowDrop = true;
        element.DragStarting += (_, e) =>
        {
            dragging = pin.Path;
            e.Data.SetData(format, "Move");
            e.AllowedOperations = DataPackageOperation.Move;
        };
        element.DropCompleted += (_, _) => dragging = null;
        element.DragOver += (_, e) =>
        {
            if (dragging == null || !e.DataView.Contains(format)) return;
            e.Handled = true;
            e.AcceptedOperation = DataPackageOperation.Move;
        };
        element.Drop += async (_, e) =>
        {
            if (dragging == null || !e.DataView.Contains(format)) return;
            string path = dragging;
            e.Handled = true;
            dragging = null;
            if (path != pin.Path) await GuardAsync(() => Edit(new { op = "reorder", path, target = pin.Path }));
        };
    }

    private void ShowPanel(int? page = null)
    {
        if (hostClosing || hostCheckingClose || hostDialog || hostReceivingInputs) return;
        if (AppWindow.Presenter is OverlappedPresenter { State: OverlappedPresenterState.Minimized } presenter)
            presenter.Restore();
        Activate();
        if (page != null) GoTo(page.Value);
    }

    private void ExitBar()
    {
        ShowPanel();
        if (!hostClosing && !hostCheckingClose && !hostDialog && !hostReceivingInputs && !PostMessage(Hwnd, 0x0010, 0, 0))
            Notify("Use the close button on Bar's main window to exit.", InfoBarSeverity.Warning);
    }

    private async Task Back()
    {
        if (writing || reviewingPin || hostReceivingInputs || menuCount != 0 ||
            VisualTreeHelper.GetOpenPopupsForXamlRoot(Root.XamlRoot).Count > 0) return;
        if (hostIndex == 0 && search.Text.Length > 0) { search.Text = ""; return; }
        if (hostIndex == 0 && taskScope != null) { FindTask(); return; }
        if (hostIndex == 1 && pinEditor.Children.Count != 0)
        {
            if (await ConfirmAsync("Cancel pin review?", "The reviewed app won't be pinned.", "Discard")) await CancelPin();
            return;
        }
        if (hostIndex == 4 && editingProfile) { await CancelProfile(); return; }
        if (hostIndex == 2 && layoutDirty) { await CancelLayout(); return; }
        if (AppWindow.Presenter is OverlappedPresenter presenter) presenter.Minimize();
    }

    private void FindTask(AppGroup? group = null, bool clear = false)
    {
        if (hostClosing || hostCheckingClose || hostDialog || hostReceivingInputs) return;
        taskScope = group?.Path ?? group?.Icon;
        if (clear || group != null) search.Text = "";
        ShowPanel(0);
        DrawTasks();
        search.Focus(FocusState.Programmatic);
        search.SelectAll();
    }

    private static void MarkSearchAction(Button button, bool selected)
    {
        button.Style = StyleFor(selected ? "AccentButtonStyle" : "DefaultButtonStyle");
        AutomationProperties.SetItemStatus(button, selected ? "Selected" : "");
    }

    private async void SearchKey(object sender, KeyRoutedEventArgs e)
    {
        if (searchActions.Count == 0 || e.Key is not (VirtualKey.Up or VirtualKey.Down or VirtualKey.Enter)) return;
        e.Handled = true;
        if (e.Key == VirtualKey.Enter)
        {
            if (!e.KeyStatus.WasKeyDown) await GuardAsync(searchActions[Math.Max(selectedAction, 0)].run);
            return;
        }
        if (selectedAction >= 0) MarkSearchAction(searchActions[selectedAction].button, false);
        selectedAction = selectedAction < 0 ? (e.Key == VirtualKey.Down ? 0 : searchActions.Count - 1)
            : (selectedAction + (e.Key == VirtualKey.Up ? -1 : 1) + searchActions.Count) % searchActions.Count;
        var current = searchActions[selectedAction].button;
        MarkSearchAction(current, true);
        current.StartBringIntoView();
    }

    private static string FormatTime(Layout layout) => DateTime.Now.ToString(
        (layout.Twelve_hour ? "h:mm" : "HH:mm") + (layout.Seconds ? ":ss" : "") + (layout.Twelve_hour ? " tt" : ""));

    private void BuildQuick()
    {
        var time = Heading("");
        time.TextWrapping = TextWrapping.Wrap;
        var month = new CalendarView { FirstDayOfWeek = Windows.Globalization.DayOfWeek.Monday,
            SelectionMode = CalendarViewSelectionMode.None, HorizontalAlignment = HorizontalAlignment.Stretch,
            MaxWidth = 520 };
        var folders = Column(Heading("Windows folders"));
        foreach (var (name, glyph) in new[] { ("Home", "\uE80F"), ("Downloads", "\uE896"), ("Desktop", "\uE7F8"),
                     ("Documents", "\uE8A5"), ("Pictures", "\uE91B") })
        {
            var open = ActionButton(name, async () => await CallAsync(new { op = "folder", name }));
            open.Content = Row(new FontIcon { Glyph = glyph, FontSize = 16 }, RustyUi.Cell(name),
                new FontIcon { Glyph = "\uE8A7", FontSize = 13 });
            open.HorizontalAlignment = open.HorizontalContentAlignment = HorizontalAlignment.Stretch;
            AutomationProperties.SetName(open, $"Open {name} in File Explorer");
            folders.Children.Add(open);
        }
        var keys = Column(Heading("Panel shortcuts"));
        foreach (var (chord, action) in new[] { ("Ctrl+F", "Find a task"), ("Ctrl+P", "Pins"), ("Ctrl+,", "Layouts"),
                     ("Ctrl+K", "Quick"), ("Ctrl+L", "Profiles"), ("Esc", "Cancel or minimize") })
            keys.Children.Add(RustyUi.Cells((Wrap(chord), 1), (Hint(action), 2)));
        var ticker = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
        void Tick() => time.Text = $"{(bar == null ? DateTime.Now.ToLongTimeString() : FormatTime(bar.Layout with { Seconds = true }))}  ·  {DateTime.Now:D}";
        ticker.Tick += (_, _) => { if (hostIndex != 3 || hostClosing) ticker.Stop(); else Tick(); };
        time.Unloaded += (_, _) => ticker.Stop();
        var page = RustyUi.Pair(Card(Column(time, month)), Column(Card(folders), Card(keys)), 684, 1.36);
        AddPage("Quick", "\uE787", new ScrollViewer { Content = page }, () =>
        {
            month.SetDisplayDate(DateTimeOffset.Now);
            Tick();
            ticker.Start();
            return Task.CompletedTask;
        });
    }
}
