using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Windows.System;

namespace RustyPreview;

public sealed partial class MainWindow
{
    private static void DescribeTile(Button button, string description)
    {
        ToolTipService.SetToolTip(button, description);
        AutomationProperties.SetName(button, description);
    }

    private void UpdateClock(BarData data)
    {
        if (clock == null || clockDetail == null || clockButton == null) return;
        var now = DateTime.Now;
        bool vertical = data.Placement.Vertical;
        string time = vertical ? now.ToString(data.Layout.Twelve_hour ? "h:mm" : "HH:mm") : FormatTime(data.Layout);
        string detail = vertical && data.Layout.Twelve_hour ? now.ToString("tt") : now.ToString(vertical ? "M/d" : "ddd, MMM d");
        if (clock.Text == time && clockDetail.Text == detail) return;
        clock.Text = time;
        clockDetail.Text = detail;
        DescribeTile(clockButton, $"{FormatTime(data.Layout)} · {now:D}\nOpen Quick folders and calendar");
    }

    private Button ClockTile(Position placement)
    {
        clock = new TextBlock
        {
            TextAlignment = TextAlignment.Center, FontSize = placement.Vertical ? 11 : 14,
            TextTrimming = TextTrimming.CharacterEllipsis,
            FontWeight = Microsoft.UI.Text.FontWeights.SemiBold
        };
        Microsoft.UI.Xaml.Documents.Typography.SetNumeralAlignment(clock, FontNumeralAlignment.Tabular);
        clockDetail = new TextBlock
        {
            TextAlignment = TextAlignment.Center, FontSize = 10, Opacity = .82,
            TextTrimming = TextTrimming.CharacterEllipsis,
            Visibility = ShowIf(placement.Vertical || placement.Thickness >= 48)
        };
        var content = Column(clock, clockDetail);
        content.Spacing = 0;
        clockButton = new Button { Content = content, Style = StyleFor("SubtleButtonStyle") };
        clockButton.Click += (_, _) => ShowPanel(3);
        return clockButton;
    }

    private Button GroupTile(AppGroup group, BarData data, BarSlot slot)
    {
        var accent = AccentBrush(data.Layout.Accent);
        var icon = TaskIcon(group);
        var layers = new Grid { Width = 26, Height = 26, Children = { icon } };
        int count = group.Windows.Length;
        if (count > 1)
        {
            layers.Children.Add(new Border
            {
                Background = accent, CornerRadius = new(8), MinWidth = 15, Height = 15, Padding = new(2, 0, 2, 0),
                VerticalAlignment = VerticalAlignment.Top, HorizontalAlignment = HorizontalAlignment.Right, Margin = new(0, -2, -2, 0),
                Child = new TextBlock
                {
                    Text = count > 9 ? "9+" : count.ToString(), FontSize = 10, TextAlignment = TextAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center, Foreground = new SolidColorBrush(Microsoft.UI.Colors.Black)
                }
            });
        }
        bool vertical = data.Placement.Vertical;
        var content = Line(layers);
        content.HorizontalAlignment = HorizontalAlignment.Center;
        content.VerticalAlignment = VerticalAlignment.Center;
        content.Spacing = 6;
        string title = count == 1 ? group.Windows[0].Title : group.Name;
        if (data.Layout.Titles && !vertical && slot.Length > 90)
            content.Children.Add(new TextBlock
            {
                Text = title, Width = slot.Length - 50, VerticalAlignment = VerticalAlignment.Center,
                TextTrimming = TextTrimming.CharacterEllipsis
            });
        var body = new Grid { Children = { content } };
        if (count > 0)
        {
            bool minimized = group.Windows.All(w => w.Minimized);
            double length = group.Active ? 22 : minimized ? 3 : 10;
            body.Children.Add(new Border
            {
                Background = accent, Opacity = minimized ? .65 : 1, Width = vertical ? 3 : length,
                Height = vertical ? length : 3, CornerRadius = new(2),
                HorizontalAlignment = data.Layout.Edge switch
                {
                    "Left" => HorizontalAlignment.Right, "Right" => HorizontalAlignment.Left, _ => HorizontalAlignment.Center
                },
                VerticalAlignment = data.Layout.Edge switch
                {
                    "Top" => VerticalAlignment.Bottom, "Bottom" => VerticalAlignment.Top, _ => VerticalAlignment.Center
                }
            });
        }
        var button = new Button
        {
            Style = StyleFor(group.Active ? "DefaultButtonStyle" : "SubtleButtonStyle"),
            Content = body, HorizontalContentAlignment = HorizontalAlignment.Stretch, VerticalContentAlignment = VerticalAlignment.Stretch
        };
        string action = count switch
        {
            0 => "Review opening this pinned app", > 1 => $"Choose from {count} windows",
            _ => group.Active ? "Minimize" : group.Windows[0].Minimized ? "Restore" : "Switch"
        };
        DescribeTile(button, $"{title}\n{action} · Right-click for options{(group.Pinned ? " · Drag to reorder" : "")}");
        if (count > 1) button.Flyout = AppMenu(group);
        else button.Click += async (_, _) => await GuardAsync(() => count == 0 ? Launch(group) : Act(group.Windows[0], "toggle"));
        button.ContextFlyout = AppMenu(group);
        if (group.Pinned)
        {
            AllowReorder(button, group);
            button.AddHandler(UIElement.PointerPressedEvent, new PointerEventHandler(async (_, args) =>
            {
                if (!args.GetCurrentPoint(button).Properties.IsMiddleButtonPressed) return;
                args.Handled = true;
                await GuardAsync(() => Launch(group));
            }), true);
        }
        return button;
    }

    private Button SettingsTile(BarData data)
    {
        string active = data.Active == null ? "" : $" · {data.Active}{(data.Modified ? " (modified)" : "")}";
        var settings = IconButton("\uE713", $"Layouts{active} · Right-click for profiles");
        settings.Click += (_, _) => ShowPanel(2);
        if (data.Warning != null)
        {
            var gear = new Grid { Children = { new FontIcon { Glyph = "\uE713", FontSize = 16 } } };
            gear.Children.Add(new Border
            {
                Width = 8, Height = 8, Background = new SolidColorBrush(Microsoft.UI.Colors.Orange),
                HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Top, CornerRadius = new(4)
            });
            settings.Content = gear;
            DescribeTile(settings, $"Session-only settings · {data.Warning}");
        }
        var menu = StripMenu();
        foreach (var profile in data.Profiles)
            MenuCommand(menu, profile.Name + (profile.Name == data.Active ? " · Active" : ""), () => SwitchProfile(profile));
        if (data.Profiles.Length > 0) menu.Items.Add(new MenuFlyoutSeparator());
        MenuCommand(menu, "Manage profiles…", () => { ShowPanel(4); return Task.CompletedTask; });
        MenuCommand(menu, "Pins…", () => { ShowPanel(1); return Task.CompletedTask; });
        MenuCommand(menu, "Quick folders and calendar", () => { ShowPanel(3); return Task.CompletedTask; });
        menu.Items.Add(new MenuFlyoutSeparator());
        MenuCommand(menu, "Hide floating bar", () => { strip?.Close(); return Task.CompletedTask; });
        MenuCommand(menu, "Exit Bar…", () => { ExitBar(); return Task.CompletedTask; });
        settings.ContextFlyout = menu;
        return settings;
    }

    private void DrawStrip(BarData data)
    {
        if (strip == null) return;
        var icons = new Canvas();
        bool vertical = data.Placement.Vertical;
        double cross = data.Placement.Thickness - 6;
        clock = clockDetail = null;
        clockButton = null;
        foreach (var slot in data.Slots.OrderBy(slot => slot.Start))
        {
            Button button;
            switch (slot.Kind)
            {
                case "Quick":
                    button = IconButton("\uE823", "Quick · calendar and folders");
                    button.Click += (_, _) => ShowPanel(3);
                    break;
                case "Search":
                    button = IconButton("\uE721", "Find a task or pin · Ctrl+F");
                    button.Click += (_, _) => FindTask();
                    break;
                case "Add":
                    button = IconButton("\uE710", "Review an app to pin");
                    button.Click += (_, _) => ShowPanel(1);
                    break;
                case "Group":
                    button = GroupTile(data.Groups[slot.Index], data, slot);
                    break;
                case "More":
                    button = new Button { Style = StyleFor("SubtleButtonStyle"), Content = slot.Hidden > 99 ? "99+" : $"+{slot.Hidden}", FontSize = 12 };
                    DescribeTile(button, $"{slot.Hidden} more apps · Show all windows and pins");
                    button.Click += (_, _) => FindTask(clear: true);
                    break;
                case "Settings":
                    button = SettingsTile(data);
                    break;
                case "Clock":
                    button = ClockTile(data.Placement);
                    break;
                case "Exit":
                    button = IconButton("\uE711", "Exit Bar… · Your apps will stay open");
                    button.Click += (_, _) => ExitBar();
                    break;
                default: throw new InvalidOperationException("Refresh the floating bar.");
            }
            button.MinWidth = button.MinHeight = 0;
            button.Padding = new(0);
            double along = Math.Max(1, slot.Length - 3);
            button.Width = vertical ? cross : along;
            button.Height = vertical ? along : cross;
            Canvas.SetLeft(button, vertical ? 2 : slot.Start + .5);
            Canvas.SetTop(button, vertical ? slot.Start + .5 : 2);
            icons.Children.Add(button);
        }
        stripBody = Card(icons);
        stripBody.Padding = new(0);
        stripBody.RequestedTheme = data.Layout.Light ? ElementTheme.Light : ElementTheme.Dark;
        stripBody.BorderBrush = AccentBrush(data.Layout.Accent);
        stripBody.CornerRadius = new(6);
        void Shortcut(VirtualKey key, Action show)
        {
            var accelerator = new KeyboardAccelerator { Key = key, Modifiers = VirtualKeyModifiers.Control };
            accelerator.Invoked += (_, e) => { e.Handled = true; show(); };
            icons.KeyboardAccelerators.Add(accelerator);
        }
        Shortcut(VirtualKey.F, () => FindTask());
        Shortcut(VirtualKey.P, () => ShowPanel(1));
        Shortcut((VirtualKey)0xBC, () => ShowPanel(2));
        Shortcut(VirtualKey.K, () => ShowPanel(3));
        Shortcut(VirtualKey.L, () => ShowPanel(4));
        AcceptPins(stripBody);
        strip.Content = stripBody;
        stripPosition = null;
        UpdatePlacement(data);
    }
}
