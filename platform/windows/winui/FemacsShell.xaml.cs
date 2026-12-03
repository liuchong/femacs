using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Femacs.WinUI
{
    public sealed partial class FemacsShellWindow : Window
    {
        public SwapChainPanel SurfacePanel => D3D12SurfaceHost;

        public FemacsShellWindow()
        {
            InitializeComponent();
            ExtendsContentIntoTitleBar = true;
            SetTitleBar(TitleBarChrome);
            SystemBackdrop = new MicaBackdrop();
        }

        public void ApplyChromeState(string title, string echo, bool dirty)
        {
            WorkspaceTitle.Text = string.IsNullOrEmpty(title) ? "FEmacs" : title;
            EchoHudText.Text = echo ?? string.Empty;
            DirtyBadge.Visibility = dirty ? Visibility.Visible : Visibility.Collapsed;
        }
    }
}
