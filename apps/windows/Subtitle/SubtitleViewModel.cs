using System.ComponentModel;
using System.Runtime.CompilerServices;
using System.Windows.Input;
using AmbientTranslate.Windows.Ipc;

namespace AmbientTranslate.Windows.Subtitle;

/// <summary>
/// Home-page view model for the subtitle golden path. Exposes only
/// human-readable state — internal words (broker/pipe/worker/epoch)
/// never appear in user-facing strings.
/// </summary>
public sealed class SubtitleViewModel : INotifyPropertyChanged, IDisposable
{
    public enum UiState
    {
        Ready,        // 准备就绪
        Initializing, // 正在初始化
        Listening,    // 正在监听
        Error,        // 出错
    }

    private readonly Func<SubtitleOrchestrator> _orchestratorFactory;
    private SubtitleOrchestrator? _orchestrator;

    public SubtitleViewModel(Func<SubtitleOrchestrator>? orchestratorFactory = null)
    {
        _orchestratorFactory = orchestratorFactory ?? CreateDefaultOrchestrator;
        StartStopCommand = new RelayCommand(_ => Toggle(), _ => State != UiState.Initializing);
    }

    private static SubtitleOrchestrator CreateDefaultOrchestrator()
    {
        // Production wiring: REAL components only. No fake engines
        // exist in this assembly by design.
        return new SubtitleOrchestrator(
            asrFactory: () => new SherpaOnnxAsrEngine(),
            overlayFactory: () => new OverlaySubtitleRenderer(),
            translatorFactory: () => new BrokerTranslationClient());
    }

    public ICommand StartStopCommand { get; }

    private UiState _state = UiState.Ready;
    public UiState State
    {
        get => _state;
        private set { _state = value; OnPropertyChanged(); OnPropertyChanged(nameof(StateText)); OnPropertyChanged(nameof(ButtonText)); }
    }

    public string StateText => State switch
    {
        UiState.Ready => "准备就绪",
        UiState.Initializing => "正在初始化…",
        UiState.Listening => "正在监听系统声音",
        UiState.Error => "出错",
        _ => "",
    };

    public string ButtonText => State == UiState.Listening ? "停止字幕" : "开始字幕";

    private string _errorText = "";
    public string ErrorText
    {
        get => _errorText;
        private set { _errorText = value; OnPropertyChanged(); OnPropertyChanged(nameof(HasError)); }
    }

    public bool HasError => ErrorText.Length > 0;

    private string _audioStatus = "系统声音：待检测";
    public string AudioStatus
    {
        get => _audioStatus;
        private set => _audioStatus = value;
    }
    // (set internally on state changes; raised via OnPropertyChanged)

    private void SetAudio(string v)
    {
        _audioStatus = v;
        OnPropertyChanged(nameof(AudioStatus));
    }

    public string ModelStatus { get; private set; } = "模型：检测中…";

    public void RefreshModelStatus()
    {
        var ok = VadFactory.Create() is { IsDefault: true } ||
                 BrokerProcessManager.FindBrokerExecutable() is not null;
        ModelStatus = ok ? "模型：已就绪" : "模型：未找到（请重新安装）";
        OnPropertyChanged(nameof(ModelStatus));
    }

    private bool _starting;

    private void Toggle()
    {
        if (State == UiState.Listening)
        {
            _orchestrator?.Stop();
            _orchestrator = null;
            State = UiState.Ready;
            ErrorText = "";
            SetAudio("系统声音：待检测");
            return;
        }
        if (_starting) return; // ignore double-clicks during startup
        _starting = true;
        State = UiState.Initializing;
        ErrorText = "";
        // Start loads models and negotiates with the translation
        // service (seconds): keep the UI thread free or the window
        // freezes and UI automation times out.
        System.Windows.Threading.Dispatcher.CurrentDispatcher.InvokeAsync(
            async () =>
            {
                try
                {
                    var orch = _orchestratorFactory();
                    orch.StateChanged += (s, err) =>
                    {
                        State = s switch
                        {
                            SubtitleOrchestrator.RunState.Listening => UiState.Listening,
                            SubtitleOrchestrator.RunState.Error => UiState.Error,
                            SubtitleOrchestrator.RunState.Idle => UiState.Ready,
                            _ => UiState.Initializing,
                        };
                        if (s == SubtitleOrchestrator.RunState.Listening)
                        {
                            SetAudio("系统声音：已连接");
                        }
                        if (s == SubtitleOrchestrator.RunState.Error)
                        {
                            ErrorText = err ?? "未知错误，请重试";
                            orch.Stop();
                            if (ReferenceEquals(_orchestrator, orch)) _orchestrator = null;
                        }
                    };
                    _orchestrator = orch;
                    await System.Threading.Tasks.Task.Run(orch.Start);
                }
                catch (Exception ex)
                {
                    State = UiState.Error;
                    ErrorText = ex.Message;
                    _orchestrator?.Dispose();
                    _orchestrator = null;
                }
                finally
                {
                    _starting = false;
                }
            });
    }

    /// <summary>GUI shutdown path: stop the run; the shared
    /// translation service keeps running by design.</summary>
    public void Dispose()
    {
        _orchestrator?.Stop();
        _orchestrator = null;
    }

    public event PropertyChangedEventHandler? PropertyChanged;

    private void OnPropertyChanged([CallerMemberName] string? name = null)
        => PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(name));

    private sealed class RelayCommand : ICommand
    {
        private readonly Action<object?> _execute;
        private readonly Predicate<object?>? _canExecute;
        public RelayCommand(Action<object?> execute, Predicate<object?>? canExecute = null)
        {
            _execute = execute;
            _canExecute = canExecute;
        }
        public bool CanExecute(object? parameter) => _canExecute?.Invoke(parameter) ?? true;
        public void Execute(object? parameter) => _execute(parameter);
        public event EventHandler? CanExecuteChanged
        {
            add => CommandManager.RequerySuggested += value;
            remove => CommandManager.RequerySuggested -= value;
        }
    }
}
