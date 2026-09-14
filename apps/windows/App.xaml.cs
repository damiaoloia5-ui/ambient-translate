// P4 shell skeleton: Home / Web / Screen / Subtitle / History /
// Glossary / Models / Settings / Diagnostics navigation with a Quick
// Control bar. Wires the broker health probe (embedded provider via
// named-pipe-free local RPC is P4.2; this skeleton probes the model
// manifest presence). No capture, no translation logic in the shell —
// the broker owns state (docs/03).

using System.Windows;
using Application = System.Windows.Application;

namespace AmbientTranslate.Windows;

public partial class App : Application
{
    protected override void OnStartup(StartupEventArgs e)
    {
        base.OnStartup(e);
        var window = new ShellWindow();
        window.Show();
    }
}
