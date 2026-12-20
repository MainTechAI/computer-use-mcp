$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition @'
using System.Windows.Forms;
public class BackgroundFixture : Form {
    protected override bool ShowWithoutActivation { get { return true; } }
    public bool ActivatedDuringTest;
    public BackgroundFixture() {
        Text = "MCP background fixture";
        ShowInTaskbar = false;
        StartPosition = FormStartPosition.Manual;
        Left = 80;
        Top = 80;
        Width = 260;
        Height = 190;
        var input = new TextBox { Name = "Input", AccessibleName = "Input", Top = 10 };
        var button = new Button { Text = "Apply", Top = 40 };
        var check = new CheckBox { Text = "Option", Top = 70 };
        var password = new TextBox { AccessibleName = "Protected", UseSystemPasswordChar = true, Top = 100 };
        Controls.AddRange(new Control[] { input, button, check, password });
        Activated += (s,e) => ActivatedDuringTest = true;
        button.Click += (s,e) => button.Text = ActivatedDuringTest ? "Activated" :
            (check.Checked && input.Text == "T3 \u2713" ? "Passed" : "Failed");
    }
}
'@ -ReferencedAssemblies System.Windows.Forms,System.Drawing
$form = New-Object BackgroundFixture
$timer = New-Object System.Windows.Forms.Timer
$timer.Interval = 45000
$timer.Add_Tick({ $form.Close() })
$timer.Start()
[System.Windows.Forms.Application]::Run($form)
