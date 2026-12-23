param([long]$EmbedIn)
$ErrorActionPreference = 'Stop'
# PowerShell runs WinForms in its oldest accessibility mode. Current apps do not.
foreach ($version in '', '.2', '.3') {
    [AppContext]::SetSwitch("Switch.UseLegacyAccessibilityFeatures$version", $false)
}
Add-Type -AssemblyName System.Windows.Forms
if ($EmbedIn) {
    # Second process: draw a button inside the window of the first one.
    Add-Type -Namespace Fixture -Name Native -MemberDefinition @'
[DllImport("user32.dll")] public static extern System.IntPtr SetParent(System.IntPtr child, System.IntPtr parent);
[DllImport("user32.dll")] public static extern bool ShowWindow(System.IntPtr window, int command);
'@
    $guest = New-Object System.Windows.Forms.Form
    $guest.TopLevel = $false
    $guest.FormBorderStyle = 'None'
    $guest.SetBounds(130, 0, 110, 40)
    $button = New-Object System.Windows.Forms.Button
    $button.Text = 'Embedded'
    $button.Width = 100
    $button.Add_Click({ $button.Text = 'Embedded pressed' })
    $guest.Controls.Add($button)
    [void][Fixture.Native]::SetParent($guest.Handle, [IntPtr]$EmbedIn)
    $guest.Visible = $true
    [void][Fixture.Native]::ShowWindow($guest.Handle, 4)
    $timer = New-Object System.Windows.Forms.Timer
    $timer.Interval = 45000
    $timer.Add_Tick({ [System.Windows.Forms.Application]::Exit() })
    $timer.Start()
    [System.Windows.Forms.Application]::Run()
    exit
}
Add-Type -TypeDefinition @'
using System.Windows.Forms;
public class BackgroundFixture : Form {
    protected override bool ShowWithoutActivation { get { return true; } }
    public bool ActivatedDuringTest;
    public BackgroundFixture() {
        Text = "MCP background fixture";
        ShowInTaskbar = false;
        Opacity = 0.01;
        StartPosition = FormStartPosition.Manual;
        Left = 80;
        Top = 80;
        Width = 260;
        Height = 190;
        var input = new TextBox { Name = "Input", AccessibleName = "Input", Top = 10 };
        var button = new Button { Name = "Apply", Text = "Apply", Top = 40 };
        var check = new CheckBox { Text = "Option", Top = 70 };
        var password = new TextBox { AccessibleName = "Protected", UseSystemPasswordChar = true, Top = 100 };
        var size = new ComboBox { Name = "Size", Left = 130, Top = 60, Width = 100, DropDownStyle = ComboBoxStyle.DropDownList };
        size.Items.AddRange(new object[] { "Small", "Large" });
        var list = new Button { Text = "Sizes", Left = 130, Top = 90 };
        list.Click += (s,e) => size.DroppedDown = !size.DroppedDown;
        Controls.AddRange(new Control[] { input, button, check, password, size, list });
        Activated += (s,e) => ActivatedDuringTest = true;
        button.Click += (s,e) => button.Text = ActivatedDuringTest ? "Activated" :
            (check.Checked && input.Text == "T3 \u2713" ? "Passed" : "Failed");
    }
}
public class DenseFixture : Form {
    protected override bool ShowWithoutActivation { get { return true; } }
    public DenseFixture() {
        Text = "MCP pagination fixture";
        ShowInTaskbar = false;
        Opacity = 0.01;
        StartPosition = FormStartPosition.Manual;
        Left = 80;
        Top = 80;
        Width = 480;
        Height = 410;
        SuspendLayout();
        for (int i = 0; i < 260; i++) {
            Controls.Add(new Button {
                Text = "Page item " + i.ToString("D3"),
                Left = (i % 20) * 22, Top = (i / 20) * 26, Width = 21, Height = 24
            });
        }
        ResumeLayout();
    }
}
'@ -ReferencedAssemblies System.Windows.Forms,System.Drawing
$form = New-Object BackgroundFixture
$dense = New-Object DenseFixture
$form.Add_Shown({
    $dense.Show()
    $arguments = "-NoProfile -STA -ExecutionPolicy Bypass -File `"$PSCommandPath`" -EmbedIn $($form.Handle)"
    $script:guest = Start-Process powershell.exe -ArgumentList $arguments -WindowStyle Hidden -PassThru
})
# Change another window between inspections without invalidating its refs.
$form.Controls['Input'].Add_TextChanged({ $dense.Controls[259].Text = "Updated item" })
$form.Controls['Apply'].Add_Click({
    $extra = New-Object System.Windows.Forms.Button
    $extra.Text = "New item"
    $extra.Top = 340
    $dense.Controls.Add($extra)
})
$timer = New-Object System.Windows.Forms.Timer
$timer.Interval = 45000
$timer.Add_Tick({ $form.Close() })
$timer.Start()
[System.Windows.Forms.Application]::Run($form)
