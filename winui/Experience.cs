using System.Text.Json;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Documents;
using Windows.System;

namespace RustyPreview;

public sealed partial class MainWindow
{
    private PauseTray? tray;
    private Microsoft.UI.Dispatching.DispatcherQueueTimer? clock;
    private Microsoft.UI.Dispatching.DispatcherQueueTimer? draftCheck;

    private static StackPanel Stack(params UIElement[] elements)
    {
        var panel = new StackPanel { Spacing = 12 };
        foreach (var element in elements) panel.Children.Add(element);
        return panel;
    }

    private static TextBlock Hint(string text)
    {
        var hint = Caption(text);
        hint.TextWrapping = TextWrapping.Wrap;
        hint.TextTrimming = TextTrimming.None;
        return hint;
    }

    private static Grid Reading(string label, TextBlock value)
    {
        var caption = Hint(label);
        caption.VerticalAlignment = VerticalAlignment.Center;
        value.TextWrapping = TextWrapping.Wrap;
        value.TextTrimming = TextTrimming.None;
        AutomationProperties.SetLabeledBy(value, caption);
        return RustyUi.Cells((caption, 1), (value, 1.32));
    }

    private static TextBlock Note(string text) => new() { Text = text, TextWrapping = TextWrapping.Wrap };
    private static string Read(JsonElement data, string key) => data.GetProperty(key).GetString() ?? "";
    private static bool Flag(JsonElement data, string key) => data.GetProperty(key).GetBoolean();

    private void BuildPages()
    {
        var title = Heading("Starting break timer…");
        title.TextWrapping = TextWrapping.Wrap;
        var caption = Hint("");
        caption.TextAlignment = TextAlignment.Center;
        var guidance = Note("");
        var completedLabel = RustyUi.Cell("", numeric: true);
        var activeLength = RustyUi.Cell("", numeric: true);
        var shortLength = RustyUi.Cell("", numeric: true);
        var longLength = RustyUi.Cell("", numeric: true);
        var awayNote = Hint("");
        var rhythmBars = new Grid { ColumnSpacing = 6 };
        var idle = RustyUi.Cell("", numeric: true);
        var availability = Note("");
        availability.TextAlignment = TextAlignment.Right;
        var gap = RustyUi.Cell("", numeric: true);
        var fallback = RustyUi.Cell("", numeric: true);
        var warning = new InfoBar { IsClosable = false, Severity = InfoBarSeverity.Warning };
        var timerWarning = new InfoBar { IsClosable = false, Severity = InfoBarSeverity.Warning,
            Message = "Using defaults because the saved schedule could not be read. Open Schedule for details." };
        var alert = new InfoBar { IsClosable = false, Severity = InfoBarSeverity.Informational };
        var scheduleAlert = new InfoBar { IsClosable = false, Title = "A break is ready", Severity = InfoBarSeverity.Informational };
        scheduleAlert.ActionButton = ActionButton("View reminder", () => { GoTo(0); return Task.CompletedTask; });
        var preview = Note("");
        var draftLabel = Heading("Cycle preview");
        var validation = new InfoBar { IsClosable = false, Severity = InfoBarSeverity.Error, Title = "Check the schedule" };
        var draft = RustyUi.Inset(Stack(draftLabel, preview));
        var inputs = new List<Control>();
        var save = new Button { Content = "Save & restart", IsEnabled = false, Style = StyleFor("AccentButtonStyle") };
        ToolTipService.SetToolTip(save, "Save schedule (Ctrl+S)");
        draftCheck = DispatcherQueue.CreateTimer();
        draftCheck.IsRepeating = false;
        draftCheck.Interval = TimeSpan.FromMilliseconds(160);
        var digits = new TextBlock { Text = "–:–", FontSize = 34, FontWeight = Microsoft.UI.Text.FontWeights.SemiBold };
        Typography.SetNumeralAlignment(digits, FontNumeralAlignment.Tabular);
        AutomationProperties.SetLabeledBy(digits, caption);
        var ring = new ProgressRing { IsActive = true, IsIndeterminate = false, Width = 170, Height = 170,
            Minimum = 0, Maximum = 100 };
        AutomationProperties.SetName(ring, "Interval progress");
        var face = new Grid { Width = 174, Height = 174 };
        face.Children.Add(ring);
        face.Children.Add(new Viewbox { Child = digits, MaxWidth = 126, StretchDirection = StretchDirection.DownOnly,
            HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center });
        var fields = new Dictionary<string, NumberBox>();
        int revision = 0;
        bool filling = false, saving = false;
        void DraftChanged()
        {
            if (filling) return;
            ++revision;
            save.IsEnabled = false;
            draftLabel.Text = "Checking schedule…";
            draftCheck.Stop();
            draftCheck.Start();
        }
        Grid Input(string key, string label, int min, int max)
        {
            var number = new NumberBox { Header = label, Minimum = min, Maximum = max, MinWidth = 0,
                SpinButtonPlacementMode = NumberBoxSpinButtonPlacementMode.Inline };
            var slider = new Slider { Minimum = min, Maximum = max, StepFrequency = 1, SmallChange = 1,
                VerticalAlignment = VerticalAlignment.Bottom };
            AutomationProperties.SetName(slider, label);
            slider.ValueChanged += (_, e) => number.Value = e.NewValue;
            number.ValueChanged += (_, e) =>
            {
                if (double.IsFinite(e.NewValue) && e.NewValue == Math.Truncate(e.NewValue))
                    slider.Value = e.NewValue;
                DraftChanged();
            };
            fields[key] = number;
            inputs.Add(number);
            inputs.Add(slider);
            return RustyUi.Pair(number, slider, 304, 1.14);
        }
        JsonElement state = default, defaults = default;
        var serial = new SemaphoreSlim(1, 1);
        bool busy = false;
        bool Loaded() => state.ValueKind == JsonValueKind.Object;
        bool Resting() => Loaded() && Read(state, "phase") == "rest";
        bool Dirty() => Loaded() && fields.Any(pair => pair.Value.Value != state.GetProperty("prefs").GetProperty(pair.Key).GetInt32());
        void Fill(JsonElement prefs)
        {
            filling = true;
            foreach (var (key, input) in fields) input.Value = prefs.GetProperty(key).GetInt32();
            filling = false;
            DraftChanged();
        }
        Dictionary<string, int> Values()
        {
            var values = new Dictionary<string, int>();
            foreach (var (key, box) in fields)
            {
                if (!double.IsFinite(box.Value) || box.Value != Math.Truncate(box.Value))
                    throw new InvalidOperationException($"Enter a whole number for {box.Header}.");
                values[key] = (int)box.Value;
            }
            return values;
        }
        draftCheck.Tick += async (_, _) =>
        {
            int version = revision;
            if (!Loaded() || hostClosing) return;
            try
            {
                var result = await CallAsync(new { op = "validate", prefs = Values() });
                if (version != revision || hostClosing) return;
                validation.IsOpen = false;
                draft.Visibility = Visibility.Visible;
                draftLabel.Text = Dirty() ? "Unsaved cycle" : "Current cycle settings";
                preview.Text = Read(result, "summary");
                save.IsEnabled = !saving && (Dirty() || Read(state, "warning").Length > 0);
            }
            catch (Exception ex)
            {
                if (version != revision || hostClosing) return;
                draft.Visibility = Visibility.Collapsed;
                validation.Message = ex.Message;
                validation.IsOpen = true;
            }
        };
        void Restore()
        {
            AppWindow.Show();
            if (AppWindow.Presenter is OverlappedPresenter { State: OverlappedPresenterState.Minimized } presenter)
                presenter.Restore();
            Activate();
            GoTo(0);
        }
        var hold = new Button { Content = "Hold" };
        var start = new Button { Content = "Start break", Style = StyleFor("AccentButtonStyle") };
        var longer = new Button { Content = "Long instead" };
        var snooze = new Button { Content = "Snooze" };
        var hide = ActionButton("Hide to tray", () =>
        {
            if (tray?.Available == true) AppWindow.Hide();
            return Task.CompletedTask;
        });
        hide.Visibility = Visibility.Collapsed;
        var retry = new Button { Content = "Retry tray", Visibility = Visibility.Collapsed };
        ToolTipService.SetToolTip(start, "Start or finish a break (Ctrl+Enter)");
        ToolTipService.SetToolTip(snooze, "Snooze (Ctrl+D)");
        ToolTipService.SetToolTip(longer, "Start a long break (Ctrl+L)");
        ToolTipService.SetToolTip(hold, "Hold or resume (Ctrl+Space)");
        ToolTipService.SetToolTip(hide, "Keep reminding while hidden (Ctrl+H)");
        hold.Click += async (_, _) => await GuardAsync(() => Send("hold"));
        start.Click += async (_, _) => await GuardAsync(() => Send(Resting() ? "finish" : "start"));
        longer.Click += async (_, _) => await GuardAsync(() => Send("long"));
        snooze.Click += async (_, _) => await GuardAsync(() => Send("snooze"));
        retry.Click += (_, _) => Install();
        void Install()
        {
            tray?.Install();
            bool available = tray?.Available == true;
            hide.Visibility = ShowIf(available);
            retry.Visibility = ShowIf(!available);
            if (!available)
            {
                if (!AppWindow.IsVisible) Restore();
                Notify("Tray notifications are unavailable. Keep the window visible or retry.", InfoBarSeverity.Warning);
            }
        }
        async Task TrayCommand(PauseTray.Command command)
        {
            switch (command)
            {
                case PauseTray.Command.Reinstall: Install(); break;
                case PauseTray.Command.Show: Restore(); break;
                case PauseTray.Command.StartOrFinish: await Send(Resting() ? "finish" : "start"); break;
                case PauseTray.Command.Snooze: await Send("snooze"); break;
                case PauseTray.Command.Hold: await Send("hold"); break;
                case PauseTray.Command.Exit:
                    Restore();
                    tray?.RequestExit();
                    break;
            }
        }
        void Render()
        {
            var prefs = state.GetProperty("prefs");
            bool held = Flag(state, "held"), due = Flag(state, "due"), canSnooze = Flag(state, "can_snooze");
            string kind = Read(state, "current");
            string next = Read(state, "next");
            string length = Read(state, "duration");
            string phase = Read(state, "phase");
            string startLabel = $"Start {next.ToLowerInvariant()} break · {length}";
            string snoozeLabel = $"Snooze {prefs.GetProperty("snooze_minutes")} min";
            title.Text = (phase switch
            {
                "waiting" => "Waiting for a pause",
                "snooze" => "Snoozed",
                "rest" => $"{kind} break in progress",
                "due" => $"{kind} break ready",
                _ => $"{kind} break ahead"
            }) + (held ? " · On hold" : "");
            digits.Text = Read(state, "time");
            ring.Value = state.GetProperty("progress").GetDouble();
            caption.Text = phase is "due" or "waiting" ? "Planned break length" : Read(state, "caption");
            guidance.Text = Read(state, "guidance");
            title.Visibility = guidance.Visibility = ShowIf(!due);
            hold.Content = held ? "Resume" : "Hold";
            hold.Style = held ? StyleFor("AccentButtonStyle") : null;
            start.Content = Resting() ? "Finish break early" : startLabel;
            start.Visibility = ShowIf(!held);
            longer.Visibility = ShowIf(!held && !Resting() && next == "Short");
            longer.Content = $"Long instead · {prefs.GetProperty("long_minutes")} min";
            snooze.Content = snoozeLabel;
            snooze.Visibility = ShowIf(canSnooze);
            alert.IsOpen = scheduleAlert.IsOpen = due;
            alert.Title = $"{next} break ready";
            alert.Message = guidance.Text;
            scheduleAlert.Message = $"{next} break · {length}.";
            int count = prefs.GetProperty("long_every").GetInt32();
            int completed = state.GetProperty("completed").GetInt32();
            completedLabel.Text = $"{completed} of {count}";
            if (rhythmBars.Children.Count != count)
            {
                rhythmBars.Children.Clear();
                rhythmBars.ColumnDefinitions.Clear();
                for (int i = 0; i < count; i++)
                {
                    var segment = new ProgressBar { Maximum = 100, Height = 8 };
                    string name = i + 1 == count ? "Long break" : $"Short break {i + 1}";
                    AutomationProperties.SetName(segment, name);
                    ToolTipService.SetToolTip(segment, name);
                    Grid.SetColumn(segment, i);
                    rhythmBars.ColumnDefinitions.Add(new ColumnDefinition());
                    rhythmBars.Children.Add(segment);
                }
            }
            int current = kind == "Long" ? count - 1 : completed;
            for (int i = 0; i < count; i++)
                ((ProgressBar)rhythmBars.Children[i]).Value = i < completed ? 100
                    : phase == "rest" && i == current ? ring.Value : 0;
            string away = Read(state, "away");
            awayNote.Visibility = ShowIf(away.Length > 0);
            awayNote.Text = $"Time away counted as a {away.ToLowerInvariant()} break.";
            activeLength.Text = $"{prefs.GetProperty("work_minutes")} min";
            shortLength.Text = $"{prefs.GetProperty("short_seconds")} s";
            longLength.Text = $"{prefs.GetProperty("long_minutes")} min";
            idle.Text = Read(state, "idle") switch { "" => "Unavailable", "00:00" => "Now", var duration => $"{duration} ago" };
            gap.Text = $"{prefs.GetProperty("quiet_seconds")} s";
            int wait = prefs.GetProperty("max_wait_minutes").GetInt32();
            fallback.Text = wait == 0 ? "Wait for a gap" : $"{wait} min";
            availability.Text = Read(state, "guard");
            warning.Message = Read(state, "warning");
            timerWarning.IsOpen = warning.IsOpen = warning.Message.Length > 0;
            tray?.Update(Read(state, "tip"), startLabel, snoozeLabel, Resting(), held, canSnooze,
                Flag(state, "notify") ? $"{next} break · {length}" : null, Flag(state, "withdraw"));
        }
        async Task Send(string op, Dictionary<string, int>? prefs = null, bool replace = false)
        {
            if ((busy && op == "tick") || hostClosing) return;
            if (!Loaded() && op != "load") throw new InvalidOperationException("Open the timer to load your schedule.");
            await serial.WaitAsync();
            busy = true;
            try
            {
                if (hostClosing) return;
                state = await CallAsync(new { op, window = (long)Hwnd, prefs, replace });
                if (op == "load")
                {
                    defaults = state.GetProperty("defaults");
                    Install();
                    clock?.Start();
                }
                if (op is "load" or "save") Fill(state.GetProperty("prefs"));
                Render();
            }
            finally { busy = false; serial.Release(); }
        }
        async Task Save()
        {
            if (saving || !Loaded()) return;
            var values = Values();
            bool replace = Read(state, "warning").Length > 0;
            if (!replace && !Dirty()) return;
            saving = true;
            save.IsEnabled = false;
            try
            {
                foreach (var input in inputs) input.IsEnabled = false;
                await CallAsync(new { op = "validate", prefs = values });
                if (fields.Any(pair => pair.Value.Value != values[pair.Key])) return;
                if ((replace || Resting()) && !await ConfirmAsync("Save and restart this cycle?",
                    (replace ? "The unreadable schedule file will be replaced. " : "") +
                    "An active break will end. A manual hold stays in place.", "Save & restart")) return;
                await Send("save", values, replace);
                GoTo(0);
                Notify("Schedule saved. Started a fresh cycle.", InfoBarSeverity.Success);
            }
            finally
            {
                foreach (var input in inputs) input.IsEnabled = true;
                saving = false;
                DraftChanged();
            }
        }
        save.Click += async (_, _) => await GuardAsync(Save);

        var controls = Stack(alert, title, guidance, RustyUi.Toolbar(start, snooze, longer, hold));
        controls.VerticalAlignment = VerticalAlignment.Center;
        var countdown = Stack(face, caption);
        countdown.Spacing = 6;
        var main = Card(RustyUi.Pair(countdown, controls, 568, .49));
        var cycle = Card(Stack(Heading("This cycle"), Reading("Breaks complete", completedLabel), rhythmBars,
            Reading("Active interval", activeLength), Reading("Short break", shortLength), Reading("Long break", longLength), awayNote));
        var checks = Card(Stack(Heading("Reminder checks"), Reading("Last input", idle),
            Reading("Windows", availability), Reading("Input gap", gap), Reading("Fallback", fallback),
            Hint("Pause uses elapsed input time, Windows notification state and foreground bounds. No keys, titles or activity history are saved.")));
        var timerPage = Stack(timerWarning, main, RustyUi.Pair(cycle, checks, 628),
            Hint("Hide to tray keeps reminders running. Right-click the icon for controls. Closing Pause ends the timer."));
        var intervals = Card(Stack(Heading("Break rhythm"),
            Input("work_minutes", "Activity · minutes", 1, 120),
            Input("short_seconds", "Short break · seconds", 15, 300),
            Input("long_minutes", "Long break · minutes", 1, 30),
            Input("long_every", "Breaks per cycle", 2, 12),
            Hint("The last break in each cycle is long.")));
        var reminders = Card(Stack(Heading("When to remind"),
            Input("quiet_seconds", "Input gap · seconds", 2, 30),
            Input("max_wait_minutes", "Fallback · minutes", 0, 30),
            Input("snooze_minutes", "Snooze · minutes", 1, 60),
            Hint("Set fallback to zero to wait indefinitely. Full-screen, presentation, away and quiet states always block reminders.")));
        var editor = Stack(warning, scheduleAlert, draft, validation, RustyUi.Pair(intervals, reminders, 690),
            Hint("Saving resets the cycle and ends an active break, but keeps a manual hold."));
        var edits = RustyUi.Toolbar(save, ActionButton("Undo edits", () =>
                { if (Loaded() && !saving) Fill(state.GetProperty("prefs")); return Task.CompletedTask; }),
                ActionButton("Use defaults", () => { if (Loaded() && !saving) Fill(defaults); return Task.CompletedTask; }));
        Task Open() => Loaded() ? Task.CompletedTask : Send("load");
        AddPage("Break timer", "\uE916", new ScrollViewer { Content = timerPage }, Open,
            RustyUi.Toolbar(ActionButton("Edit schedule", () => { GoTo(1); return Task.CompletedTask; }), hide, retry));
        AddPage("Schedule", "\uE787", new ScrollViewer { Content = editor }, Open, edits);
        CanClosePreviewAsync = async () => !saving && !busy && (!Dirty() || await ConfirmAsync("Discard schedule edits?",
            "The changes have not been saved. Closing Pause also stops reminders.", "Discard"));
        tray = new PauseTray(Hwnd, command => DispatcherQueue.TryEnqueue(async () => await GuardAsync(() => TrayCommand(command))));
        clock = DispatcherQueue.CreateTimer();
        clock.Interval = TimeSpan.FromSeconds(1);
        clock.Tick += async (_, _) => await GuardAsync(() => Send("tick"));
        AddAccelerator(VirtualKey.Space, VirtualKeyModifiers.Control, async () => await GuardAsync(() => Send("hold")));
        AddAccelerator(VirtualKey.Enter, VirtualKeyModifiers.Control, async () =>
        {
            if (hostIndex == 0 && Loaded() && !Flag(state, "held"))
                await GuardAsync(() => Send(Resting() ? "finish" : "start"));
        });
        AddAccelerator(VirtualKey.D, VirtualKeyModifiers.Control, async () =>
        {
            if (hostIndex == 0 && Loaded() && Flag(state, "can_snooze")) await GuardAsync(() => Send("snooze"));
        });
        AddAccelerator(VirtualKey.L, VirtualKeyModifiers.Control, async () =>
        {
            if (hostIndex == 0 && Loaded() && longer.Visibility == Visibility.Visible) await GuardAsync(() => Send("long"));
        });
        AddAccelerator(VirtualKey.S, VirtualKeyModifiers.Control, async () =>
        {
            if (hostIndex == 1) await GuardAsync(Save);
        });
        AddAccelerator(VirtualKey.H, VirtualKeyModifiers.Control, () =>
        {
            if (tray?.Available == true) AppWindow.Hide();
        });
    }

    partial void OnPreviewClosed()
    {
        clock?.Stop();
        draftCheck?.Stop();
        tray?.Dispose();
    }
}
