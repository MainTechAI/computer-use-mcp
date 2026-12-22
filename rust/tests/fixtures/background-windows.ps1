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
        Controls.AddRange(new Control[] { input, button, check, password });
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
$form.Add_Shown({ $dense.Show() })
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
