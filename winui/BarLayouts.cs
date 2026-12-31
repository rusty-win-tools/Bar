using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Windows.System;

namespace RustyPreview;

public sealed partial class MainWindow
{
    private readonly StackPanel layoutEditor = Column();
    private readonly StackPanel profilesPanel = Column();
    private readonly ScrollViewer profileView = new();
    private bool layoutDirty, editingProfile, profileDirty;
    private Func<Task>? saveProfile, saveLayout;

    private static Grid LayoutPreview(BarData state, Layout layout, string name)
    {
        bool vertical = layout.Edge is "Left" or "Right";
        var selected = state.Displays.FirstOrDefault(d => d.Id == layout.Display);
        var monitor = selected ?? state.Displays.FirstOrDefault(d => d.Primary) ?? state.Displays[0];
        var b = monitor.Bounds;
        double aspect = Math.Clamp((b[2] - b[0]) / (double)Math.Max(1, b[3] - b[1]), .5, 2.6);
        double width = Math.Min(124, 84 * aspect), height = width / aspect;
        bool offline = layout.Display != null && selected == null;
        var accent = AccentBrush(layout.Accent);
        var surface = new Grid
        {
            Width = width, Height = height,
            Background = new SolidColorBrush(layout.Light ? Microsoft.UI.Colors.WhiteSmoke : Microsoft.UI.Colors.Black),
            CornerRadius = new(5)
        };
        double thickness = layout.Size switch { "Slim" => 5, "Large" => 9, _ => 7 };
        double length = ((vertical ? height : width) - 6) * (layout.Stretch ? 1 : .62);
        surface.Children.Add(new Border
        {
            Background = accent, CornerRadius = new(2), Margin = new(3),
            Width = vertical ? thickness : length, Height = vertical ? length : thickness,
            HorizontalAlignment = layout.Edge switch
            {
                "Left" => HorizontalAlignment.Left, "Right" => HorizontalAlignment.Right, _ => HorizontalAlignment.Center
            },
            VerticalAlignment = layout.Edge switch
            {
                "Top" => VerticalAlignment.Top, "Bottom" => VerticalAlignment.Bottom, _ => VerticalAlignment.Center
            }
        });
        string screen = offline ? $"Disconnected · using {monitor.Name}" :
            selected == null ? $"Follow primary · {monitor.Name}" : selected.Name;
        string theme = layout.Light ? "Light" : "Dark";
        var lines = Column(Label(name), Caption($"{layout.Edge} · {layout.Size} · {screen}"),
            Caption($"{theme} · {state.Accents[layout.Accent]} · {FormatTime(layout with { Seconds = layout.Seconds && !vertical })}"),
            Caption($"{(layout.Stretch ? "Stretched" : "Centered")} · {(layout.Only_here ? "This display" : "All displays")} · {(layout.Retract ? "Retracts" : "Stays open")}"));
        lines.Spacing = 2;
        ToolTipService.SetToolTip(lines, $"{name}\n{screen}\n{(layout.Titles && !vertical ? "Window titles" : "Icons only")}");
        return Row(new Grid { Width = 128, Height = 88, Children = { surface } }, lines,
            new Border { Background = accent, Width = 6, Height = 38, CornerRadius = new(3) });
    }

    private static StackPanel AppearanceForm(BarData state, Layout initial, Action<Layout> changed)
    {
        static ComboBox Options(string header, string current, params string[] values)
        {
            var box = new ComboBox { Header = header, MinWidth = 136 };
            foreach (string value in values) box.Items.Add(value);
            box.SelectedItem = current;
            return box;
        }
        var display = new ComboBox { Header = "Display", HorizontalAlignment = HorizontalAlignment.Stretch };
        display.Items.Add(new ComboBoxItem { Content = "Follow primary display" });
        display.SelectedIndex = 0;
        foreach (var monitor in state.Displays)
        {
            var bounds = monitor.Bounds;
            display.Items.Add(new ComboBoxItem
            {
                Tag = monitor.Id,
                Content = $"{monitor.Name}  ·  {bounds[2] - bounds[0]} × {bounds[3] - bounds[1]}  ·  {monitor.Dpi * 100 / 96}%"
            });
            if (monitor.Id == initial.Display) display.SelectedIndex = display.Items.Count - 1;
        }
        if (initial.Display != null && display.SelectedIndex == 0)
        {
            display.Items.Add(new ComboBoxItem { Content = "Disconnected · keep this display and use primary for now", Tag = initial.Display });
            display.SelectedIndex = display.Items.Count - 1;
        }
        var edge = Options("Edge", initial.Edge, "Top", "Bottom", "Left", "Right");
        var size = Options("Size", initial.Size, "Slim", "Regular", "Large");
        var theme = Options("Theme", initial.Light ? "Light" : "Dark", "Light", "Dark");
        var accent = new ComboBox { Header = "Accent", MinWidth = 136 };
        for (int i = 0; i < state.Accents.Length; i++)
        {
            var color = new Border { Width = 18, Height = 18, CornerRadius = new(9), Background = AccentBrush(i) };
            var item = new ComboBoxItem { Content = Line(color, Wrap(state.Accents[i])) };
            AutomationProperties.SetName(item, state.Accents[i]);
            accent.Items.Add(item);
        }
        accent.SelectedIndex = initial.Accent;
        var stretch = new CheckBox { Content = "Fill the display edge", IsChecked = initial.Stretch };
        var retract = new CheckBox { Content = "Retract after one second away · hover the rail to reveal", IsChecked = initial.Retract };
        var onlyHere = new CheckBox { Content = "Only windows on the selected display", IsChecked = initial.Only_here };
        var titles = new CheckBox { Content = "Window titles on horizontal bars", IsChecked = initial.Titles };
        var twelve = new CheckBox { Content = "12-hour clock", IsChecked = initial.Twelve_hour };
        var seconds = new CheckBox { Content = "Seconds on horizontal bars", IsChecked = initial.Seconds };
        var preview = new ContentControl { HorizontalContentAlignment = HorizontalAlignment.Stretch };
        void Update()
        {
            var current = new Layout((string)edge.SelectedItem, (string)size.SelectedItem,
                titles.IsChecked == true, stretch.IsChecked == true, (display.SelectedItem as ComboBoxItem)?.Tag as string,
                onlyHere.IsChecked == true, twelve.IsChecked == true, seconds.IsChecked == true, retract.IsChecked == true,
                theme.SelectedIndex == 0, accent.SelectedIndex);
            titles.IsEnabled = seconds.IsEnabled = current.Edge is "Top" or "Bottom";
            preview.Content = LayoutPreview(state, current, "Preview");
            changed(current);
        }
        foreach (var option in new[] { display, edge, size, theme, accent }) option.SelectionChanged += (_, _) => Update();
        foreach (var option in new[] { titles, stretch, twelve, seconds, onlyHere, retract }) option.Click += (_, _) => Update();
        Update();
        return Column(preview, display, Line(edge, size), stretch, retract, onlyHere,
            Wrap("Bar stays inside the work area without reserving space. It hides behind full-screen apps on this display."),
            Line(theme, accent), titles, Line(twelve, seconds));
    }

    private async Task SaveAppearance(Layout layout, string name = "", string? original = null, bool apply = true)
    {
        if (writing) return;
        if (name.Length > 0 && original != null &&
            !await ConfirmAsync("Update this profile?", $"Replace {original} with the reviewed settings for {name}?", "Update")) return;
        if (name.Length > 0 && apply && layoutDirty &&
            !await ConfirmAsync("Replace the layout draft?", "Applying this profile will discard any pending edits on Layouts.", "Apply")) return;
        await Edit(new
        {
            op = "saveLayout", name, original, apply, display = layout.Display, edge = layout.Edge,
            size = layout.Size, onlyHere = layout.Only_here, stretch = layout.Stretch, titles = layout.Titles,
            twelve = layout.Twelve_hour, seconds = layout.Seconds, light = layout.Light, accent = layout.Accent, retract = layout.Retract
        }, () =>
        {
            if (apply) layoutDirty = false;
            if (name.Length > 0) editingProfile = profileDirty = false;
        });
        if (bar?.Warning == null) Notify(!apply ? "Profile saved without switching the live bar." :
            strip == null ? "Layout saved. Use Tasks to show the floating bar." : "Layout applied.", InfoBarSeverity.Success);
    }

    private void DrawLayout(BarData state)
    {
        layoutEditor.Children.Clear();
        var draft = state.Layout;
        layoutEditor.Children.Add(Heading((state.Active ?? "Current layout") + (state.Modified ? " · Modified" : "")));
        layoutEditor.Children.Add(Wrap("Apply changes to the live bar only, or save a separate copy in Profiles. All layouts share your pins."));
        var controls = AppearanceForm(state, state.Layout, next =>
        {
            draft = next;
            layoutDirty = draft != state.Layout;
        });
        saveLayout = () => SaveAppearance(draft);
        controls.Children.Add(Line(ActionButton("Apply layout", saveLayout, true),
            ActionButton("Save as profile…", () => { BeginProfile(draft: draft); return Task.CompletedTask; }),
            ActionButton("Discard edits", CancelLayout)));
        layoutEditor.Children.Add(Card(controls));
        layoutEditor.Children.Add(Wrap("Ctrl+F · Tasks    Ctrl+P · Pins    Ctrl+K · Quick    Ctrl+L · Profiles    Ctrl+, · Layouts    Esc · Cancel or minimize this panel"));
    }

    private async Task CancelLayout()
    {
        if (bar == null || writing) return;
        if (layoutDirty && !await ConfirmAsync("Discard layout edits?", "Keep the current bar unchanged?", "Discard")) return;
        DrawLayout(bar);
    }

    private void BuildProfiles()
    {
        profileView.Content = profilesPanel;
        AddPage("Profiles", "\uE8B7", profileView, () => Refresh(),
            ActionButton("Save current…", () => { BeginProfile(); return Task.CompletedTask; }, true));
        AddAccelerator(VirtualKey.S, VirtualKeyModifiers.Control, async () =>
        {
            if (writing) return;
            if (hostIndex == 2 && saveLayout != null) await GuardAsync(saveLayout);
            else if (hostIndex == 4)
            {
                if (editingProfile && saveProfile != null) await GuardAsync(saveProfile);
                else BeginProfile();
            }
        });
    }

    private void BeginProfile(Profile? original = null, Layout? draft = null)
    {
        if (bar == null || writing) return;
        if (editingProfile) { ShowPanel(4); Notify("Finish editing the current profile before opening another."); return; }
        if (original == null && bar.Profiles.Length >= 16) { Notify("Remove a profile before adding another."); return; }
        var state = bar;
        editingProfile = true;
        if (hostIndex != 4) GoTo(4);
        profilesPanel.Children.Clear();
        profilesPanel.Children.Add(Heading(original == null ? "New profile" : $"Edit {original.Name}"));
        var name = new TextBox { Header = "Profile name", MaxLength = 40, Text = original?.Name ?? "", PlaceholderText = "Desk or Presentation" };
        bool applyInitially = original == null || original.Name == state.Active && (!state.Modified || draft != null);
        var apply = new CheckBox { Content = "Use on Bar after saving", IsChecked = applyInitially };
        var initial = original?.Appearance ?? state.Layout;
        var value = draft ?? initial;
        var settings = new ContentControl { HorizontalContentAlignment = HorizontalAlignment.Stretch };
        void Changed() => profileDirty = name.Text != (original?.Name ?? "") || apply.IsChecked != applyInitially || value != initial;
        void Fill(Layout current) => settings.Content = AppearanceForm(state, current, next => { value = next; Changed(); });
        Fill(value);
        name.TextChanged += (_, _) => Changed();
        apply.Click += (_, _) => Changed();
        async Task Save()
        {
            string title = name.Text.Trim();
            if (title.Length == 0) { Notify("Name the profile first."); name.Focus(FocusState.Keyboard); return; }
            await SaveAppearance(value, title, original?.Name, apply.IsChecked == true);
        }
        saveProfile = Save;
        name.KeyDown += async (_, e) =>
        {
            if (e.Key != VirtualKey.Enter || e.KeyStatus.WasKeyDown) return;
            e.Handled = true;
            await GuardAsync(Save);
        };
        var actions = Line(ActionButton("Save profile", Save, true), ActionButton("Cancel", CancelProfile));
        if (original != null) actions.Children.Add(ActionButton("Copy live settings", () =>
        {
            if (bar != null) Fill(bar.Layout);
            return Task.CompletedTask;
        }));
        profilesPanel.Children.Add(Card(Column(name, apply, actions, settings)));
        profileView.ChangeView(null, 0, null, true);
        DispatcherQueue.TryEnqueue(() => { name.Focus(FocusState.Keyboard); name.SelectAll(); });
    }

    private async Task CancelProfile()
    {
        if (bar == null || writing) return;
        if (profileDirty && !await ConfirmAsync("Discard profile edits?", "The saved profile and live bar will stay unchanged.", "Discard")) return;
        editingProfile = profileDirty = false;
        DrawProfiles(bar);
    }

    private async Task SwitchProfile(Profile profile)
    {
        ShowPanel();
        if (bar == null || writing || hostReceivingInputs) return;
        if (editingProfile) { Notify("Finish editing the current profile first."); return; }
        string notice = bar.Profiles.Any(p => p.Appearance == bar.Layout) ? "" : "\nThe live bar has no matching saved profile.";
        if (layoutDirty) notice += "\nYour pending layout edits will be discarded.";
        if (!await ConfirmAsync("Switch profile?", $"Use {profile.Name} on Bar? Your pins won't change.{notice}", "Apply")) return;
        await Edit(new { op = "applyProfile", name = profile.Name }, () => layoutDirty = false);
        if (bar?.Warning == null) Notify($"Using {profile.Name}.", InfoBarSeverity.Success);
    }

    private void DrawProfiles(BarData state)
    {
        saveProfile = null;
        profilesPanel.Children.Clear();
        profilesPanel.Children.Add(Wrap($"{state.Profiles.Length} of 16 profiles · Ctrl+S saves a new copy. Click a preview or use ↑ ↓ and Enter to switch. All profiles share your pins."));
        if (state.Profiles.Length == 0)
        {
            profilesPanel.Children.Add(Card(LayoutPreview(state, state.Layout, "Current bar")));
            profilesPanel.Children.Add(Wrap("Save the current bar, then customize a second profile for another display or task."));
            return;
        }
        var buttons = new List<Button>();
        Button? active = null;
        foreach (var profile in state.Profiles)
        {
            bool current = profile.Name == state.Active;
            string title = profile.Name + (current ? state.Modified ? " · Modified" : " · Active" : "");
            var button = ActionButton(title, () => SwitchProfile(profile));
            button.HorizontalAlignment = HorizontalAlignment.Stretch;
            button.HorizontalContentAlignment = HorizontalAlignment.Stretch;
            button.Content = LayoutPreview(state, profile.Appearance, title);
            AutomationProperties.SetName(button, $"Switch to {title} · {profile.Appearance.Edge} · {profile.Appearance.Size}");
            if (current) { active = button; button.BorderBrush = AccentBrush(profile.Appearance.Accent); }
            int index = buttons.Count;
            buttons.Add(button);
            button.PreviewKeyDown += async (_, e) =>
            {
                if (e.Key == VirtualKey.Enter)
                {
                    e.Handled = true;
                    if (!e.KeyStatus.WasKeyDown) await GuardAsync(() => SwitchProfile(profile));
                    return;
                }
                if (e.Key is not (VirtualKey.Up or VirtualKey.Down)) return;
                e.Handled = true;
                var next = buttons[(index + (e.Key == VirtualKey.Up ? -1 : 1) + buttons.Count) % buttons.Count];
                next.Focus(FocusState.Keyboard);
                next.StartBringIntoView();
            };
            var actions = Column(ActionButton("Edit", () => { BeginProfile(profile); return Task.CompletedTask; }),
                ActionButton("Remove…", async () =>
                {
                    if (await ConfirmAsync("Remove profile?", $"Remove {profile.Name}? The live layout and pins will not change.", "Remove"))
                        await Edit(new { op = "removeProfile", name = profile.Name });
                }));
            if (current && state.Modified) actions.Children.Add(ActionButton("Update…", () =>
            {
                BeginProfile(profile, state.Layout);
                return Task.CompletedTask;
            }));
            var row = new Grid { ColumnSpacing = 12 };
            row.ColumnDefinitions.Add(new ColumnDefinition());
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            Grid.SetColumn(actions, 1);
            row.Children.Add(button);
            row.Children.Add(actions);
            profilesPanel.Children.Add(row);
        }
        if (hostIndex == 4) DispatcherQueue.TryEnqueue(() =>
        {
            if (hostIndex == 4 && !editingProfile) (active ?? buttons[0]).Focus(FocusState.Keyboard);
        });
    }
}
