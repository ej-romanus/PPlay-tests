# Saves a picture of the screen, or of a part of it: powershell -File screen.ps1 <file.png> [x y width height]
param([string]$File, [int]$X = 0, [int]$Y = 0, [int]$Width = 0, [int]$Height = 0)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
# In the screen's own pixels, also where Windows shows everything larger.
Add-Type -Namespace PPlay -Name Screen -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr value);'
[void][PPlay.Screen]::SetProcessDpiAwarenessContext([IntPtr](-4))
if ($Width -eq 0) { $all = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; $X = $all.X; $Y = $all.Y; $Width = $all.Width; $Height = $all.Height }
$picture = New-Object System.Drawing.Bitmap $Width, $Height
[System.Drawing.Graphics]::FromImage($picture).CopyFromScreen($X, $Y, 0, 0, $picture.Size)
$picture.Save($File, [System.Drawing.Imaging.ImageFormat]::Png)
"$Width x $Height"
