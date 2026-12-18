param([switch]$Test,[switch]$Smoke)
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'Components.ps1')
. (Join-Path $PSScriptRoot 'ModMenu.ps1')
if(Test-Path -LiteralPath (Join-Path $PSScriptRoot 'GamePath.ps1')){. (Join-Path $PSScriptRoot 'GamePath.ps1')}else{. (Join-Path $PSScriptRoot '../release/GamePath.ps1')}
function Update-Ini($lines,$values){
    $result = foreach($line in $lines){
        if($line -match '^(\w+)=' -and $values.Contains($Matches[1])){continue}
        $line
    }
    $result
    foreach($key in $values.Keys){"$key=$($values[$key])"}
}
if($Test){
    $a=Update-Ini @('X=1','Other=a=b','X=2') @{X='3'}
    if(($a -join ',') -ne 'Other=a=b,X=3'){throw 'INI'}
    return 'INI update verified'
}
Add-Type -AssemblyName PresentationFramework,PresentationCore,WindowsBase,System.Windows.Forms
# The XAML stays in the hash-checked script. No external theme code is loaded.
$xaml=@'
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
 xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml" Title="Aurora | Orbit"
 Width="1060" Height="704" WindowStartupLocation="CenterScreen" WindowStyle="None" ResizeMode="CanMinimize"
 FontFamily="Segoe UI" FontSize="14" Foreground="#F1F5F6" Background="#15181C"
 UseLayoutRounding="True" TextOptions.TextFormattingMode="Display" TextOptions.TextRenderingMode="ClearType">
 <Window.Resources>
  <SolidColorBrush x:Key="Mint" Color="#59E8C1"/>
  <SolidColorBrush x:Key="Dim" Color="#A0ABB5"/>
  <Style TargetType="Button">
   <Setter Property="Cursor" Value="Hand"/><Setter Property="Foreground" Value="#E6EEF2"/>
   <Setter Property="Background" Value="#262B32"/><Setter Property="Padding" Value="16,9"/>
   <Setter Property="FontWeight" Value="SemiBold"/>
   <Setter Property="Template"><Setter.Value><ControlTemplate TargetType="Button">
    <Border x:Name="box" Background="{TemplateBinding Background}" CornerRadius="7" Padding="{TemplateBinding Padding}">
     <ContentPresenter VerticalAlignment="Center" HorizontalAlignment="Center"/>
    </Border>
    <ControlTemplate.Triggers>
     <Trigger Property="IsMouseOver" Value="True"><Setter TargetName="box" Property="Opacity" Value="0.82"/></Trigger>
     <Trigger Property="IsPressed" Value="True"><Setter TargetName="box" Property="Opacity" Value="0.64"/></Trigger>
    </ControlTemplate.Triggers>
   </ControlTemplate></Setter.Value></Setter>
  </Style>
  <Style x:Key="Caption" TargetType="TextBlock">
   <Setter Property="FontSize" Value="11"/><Setter Property="FontWeight" Value="Bold"/>
   <Setter Property="Foreground" Value="#96A4AE"/>
  </Style>
  <Style x:Key="Nav" TargetType="RadioButton">
   <Setter Property="Foreground" Value="#B4BFC9"/><Setter Property="Cursor" Value="Hand"/>
   <Setter Property="FontWeight" Value="SemiBold"/><Setter Property="Height" Value="45"/>
   <Setter Property="Margin" Value="0,2"/>
   <Setter Property="Template"><Setter.Value><ControlTemplate TargetType="RadioButton">
    <Border x:Name="tile" CornerRadius="7" Background="Transparent">
     <StackPanel Orientation="Horizontal" VerticalAlignment="Center" Margin="16,0">
      <TextBlock Width="34" Text="{TemplateBinding Tag}" FontFamily="Segoe MDL2 Assets" FontSize="17" VerticalAlignment="Center"/>
      <ContentPresenter VerticalAlignment="Center"/>
     </StackPanel>
    </Border>
    <ControlTemplate.Triggers>
     <Trigger Property="IsMouseOver" Value="True"><Setter TargetName="tile" Property="Background" Value="#22272E"/></Trigger>
     <Trigger Property="IsChecked" Value="True"><Setter TargetName="tile" Property="Background" Value="#15332F"/>
      <Setter Property="Foreground" Value="{StaticResource Mint}"/></Trigger>
    </ControlTemplate.Triggers>
   </ControlTemplate></Setter.Value></Setter>
  </Style>
  <Style TargetType="ListBox">
   <Setter Property="Background" Value="#0C0F12"/><Setter Property="BorderThickness" Value="0"/>
   <Setter Property="ScrollViewer.HorizontalScrollBarVisibility" Value="Disabled"/>
   <Setter Property="ScrollViewer.VerticalScrollBarVisibility" Value="Disabled"/>
   <Setter Property="ItemsPanel"><Setter.Value><ItemsPanelTemplate><StackPanel Orientation="Horizontal"/></ItemsPanelTemplate></Setter.Value></Setter>
   <Setter Property="Template"><Setter.Value><ControlTemplate TargetType="ListBox">
    <Border CornerRadius="7" Background="{TemplateBinding Background}" Padding="4"><ItemsPresenter/></Border>
   </ControlTemplate></Setter.Value></Setter>
  </Style>
  <Style TargetType="ListBoxItem">
   <Setter Property="Foreground" Value="#B1BBC5"/><Setter Property="Cursor" Value="Hand"/>
   <Setter Property="FontSize" Value="13"/><Setter Property="FontWeight" Value="SemiBold"/>
   <Setter Property="Template"><Setter.Value><ControlTemplate TargetType="ListBoxItem">
    <Border x:Name="segment" Background="Transparent" CornerRadius="5" Padding="15,0" Height="31" MinWidth="53">
     <ContentPresenter VerticalAlignment="Center" HorizontalAlignment="Center"/>
    </Border>
    <ControlTemplate.Triggers>
     <Trigger Property="IsMouseOver" Value="True"><Setter TargetName="segment" Property="Background" Value="#232B30"/></Trigger>
     <Trigger Property="IsSelected" Value="True"><Setter TargetName="segment" Property="Background" Value="{StaticResource Mint}"/><Setter Property="Foreground" Value="#08251F"/></Trigger>
    </ControlTemplate.Triggers>
   </ControlTemplate></Setter.Value></Setter>
  </Style>
  <Style TargetType="CheckBox">
   <Setter Property="Cursor" Value="Hand"/>
   <Setter Property="Template"><Setter.Value><ControlTemplate TargetType="CheckBox">
    <Border Width="44" Height="24" CornerRadius="12" x:Name="track" Background="#424C55" Padding="4">
     <Ellipse Width="16" Height="16" HorizontalAlignment="Left" x:Name="dot" Fill="#E8EDF1"/>
    </Border>
    <ControlTemplate.Triggers>
     <Trigger Property="IsChecked" Value="True"><Setter TargetName="track" Property="Background" Value="{StaticResource Mint}"/>
      <Setter TargetName="dot" Property="HorizontalAlignment" Value="Right"/><Setter TargetName="dot" Property="Fill" Value="#08251F"/></Trigger>
     <Trigger Property="IsMouseOver" Value="True"><Setter TargetName="track" Property="Opacity" Value=".8"/></Trigger>
    </ControlTemplate.Triggers>
   </ControlTemplate></Setter.Value></Setter>
  </Style>
 </Window.Resources>
 <Border BorderBrush="#353C43" BorderThickness="1">
 <Grid x:Name="surface" Background="#171A1F">
  <Grid.RowDefinitions><RowDefinition Height="*"/><RowDefinition Height="88"/></Grid.RowDefinitions>
  <Grid.ColumnDefinitions><ColumnDefinition Width="214"/><ColumnDefinition Width="*"/></Grid.ColumnDefinitions>
  <Grid Background="#101216">
   <StackPanel Margin="15,0">
    <StackPanel Orientation="Horizontal" Margin="11,29,0,41">
     <Viewbox Width="33" Height="32"><Canvas Width="36" Height="32">
      <Path Fill="#5FF1CC" Data="M0,31 L15,2 Q18,-2 21,2 L24,8 L11,31 Z"/>
      <Path Fill="#29BDA6" Data="M14,31 L25.5,11 L36,31 L25,31 L23,26 L20,31 Z"/>
     </Canvas></Viewbox>
     <TextBlock Text="Aurora" FontFamily="Segoe UI Semibold" FontSize="26" Margin="10,-3,0,0"/>
    </StackPanel>
    <RadioButton Style="{StaticResource Nav}" x:Name="homeNav" Content="Play" Tag="&#xE768;" IsChecked="True"/>
    <RadioButton Style="{StaticResource Nav}" x:Name="imageNav" Content="Graphics" Tag="&#xE7F4;"/>
    <RadioButton Style="{StaticResource Nav}" x:Name="labNav" Content="Experiments" Tag="&#xE9D9;"/>
    <RadioButton Style="{StaticResource Nav}" x:Name="toolsNav" Content="Tools" Tag="&#xE90F;"/>
    <RadioButton Style="{StaticResource Nav}" x:Name="componentsNav" Content="Components" Tag="&#xE896;"/>
   </StackPanel>
   <StackPanel VerticalAlignment="Bottom" Margin="26,0,18,24">
    <TextBlock Style="{StaticResource Caption}" Text="YOUR SYSTEM" Margin="0,0,0,13"/>
    <TextBlock x:Name="adapter" Text="Graphics adapter" FontSize="13" FontWeight="SemiBold" TextWrapping="Wrap"/>
    <TextBlock x:Name="monitor" Foreground="{StaticResource Dim}" FontSize="12" Margin="0,5,0,0" TextWrapping="Wrap"/>
    <Border Height="1" Background="#2B3036" Margin="0,21,8,16"/>
    <TextBlock Text="Orbit   /   Experimental Two" Foreground="#8C99A5" FontSize="12"/>
   </StackPanel>
  </Grid>
  <Grid Grid.Column="1">
   <Grid.RowDefinitions><RowDefinition Height="172"/><RowDefinition Height="*"/></Grid.RowDefinitions>
   <Grid ClipToBounds="True">
    <Image x:Name="sky" Stretch="UniformToFill"/>
    <Rectangle><Rectangle.Fill><LinearGradientBrush StartPoint="0,0" EndPoint="1,0">
     <GradientStop Color="#F4161A1F" Offset="0"/><GradientStop Color="#AB12171B" Offset=".34"/><GradientStop Color="#080B181B" Offset=".8"/>
    </LinearGradientBrush></Rectangle.Fill></Rectangle>
    <Rectangle><Rectangle.Fill><LinearGradientBrush StartPoint="0,0" EndPoint="0,1">
     <GradientStop Color="#68060A10" Offset="0"/><GradientStop Color="#00171A1F" Offset=".33"/><GradientStop Color="#00171A1F" Offset=".69"/><GradientStop Color="#FF171A1F" Offset="1"/>
    </LinearGradientBrush></Rectangle.Fill></Rectangle>
    <StackPanel VerticalAlignment="Center" Margin="36,12,0,0">
     <TextBlock x:Name="kicker" Text="GAME PROFILE" Style="{StaticResource Caption}" Foreground="{StaticResource Mint}"/>
     <TextBlock x:Name="titleText" Text="Grand Theft Auto VI" FontWeight="Bold" FontSize="33" Margin="0,4,0,5"/>
     <TextBlock x:Name="hint" Foreground="#D4E0E3"/>
    </StackPanel>
   </Grid>
   <ScrollViewer x:Name="scroll" Grid.Row="1" VerticalScrollBarVisibility="Auto" HorizontalScrollBarVisibility="Disabled" Padding="36,9,36,14">
    <Grid>
     <StackPanel x:Name="home"/>
     <StackPanel x:Name="picture" Visibility="Collapsed"/>
     <StackPanel x:Name="lab" Visibility="Collapsed"/>
     <StackPanel x:Name="tools" Visibility="Collapsed"/>
     <StackPanel x:Name="components" Visibility="Collapsed"/>
    </Grid>
   </ScrollViewer>
  </Grid>
  <Grid Grid.ColumnSpan="2" Height="34" VerticalAlignment="Top">
   <Border Background="Transparent" x:Name="dragArea" Margin="0,0,94,0"/>
   <StackPanel HorizontalAlignment="Right" Orientation="Horizontal">
    <Button x:Name="minus" AutomationProperties.Name="Minimize" Background="Transparent" FontFamily="Segoe MDL2 Assets" FontSize="12" Content="&#xE921;" Width="45" Padding="0"/>
    <Button x:Name="exitButton" AutomationProperties.Name="Close" Background="Transparent" FontFamily="Segoe MDL2 Assets" FontSize="12" Content="&#xE8BB;" Width="45" Padding="0"/>
   </StackPanel>
  </Grid>
  <Border Grid.Row="1" Grid.ColumnSpan="2" Background="#101317" BorderThickness="0,1,0,0" BorderBrush="#2C3239" Padding="26,0,32,0">
   <Grid VerticalAlignment="Center">
    <Grid.ColumnDefinitions><ColumnDefinition Width="188"/><ColumnDefinition Width="*"/><ColumnDefinition Width="112"/><ColumnDefinition Width="185"/></Grid.ColumnDefinitions>
    <StackPanel Orientation="Horizontal" VerticalAlignment="Center">
     <Ellipse x:Name="light" Fill="#F8C76A" Width="8" Height="8" Margin="0,0,9,0"/>
     <TextBlock x:Name="status" FontWeight="SemiBold" Text="Select game folder"/>
    </StackPanel>
    <Border Grid.Column="1" Background="#1B2026" BorderBrush="#323A43" BorderThickness="1" CornerRadius="7" Padding="13,0" Height="42" Margin="0,0,8,0">
     <DockPanel>
      <TextBlock FontFamily="Segoe MDL2 Assets" Text="&#xE8B7;" Margin="0,0,10,0" VerticalAlignment="Center" Foreground="{StaticResource Dim}"/>
      <Grid>
       <TextBlock x:Name="placeholder" Text="Paste your GTA VI folder path" Foreground="#97A4B0" VerticalAlignment="Center" IsHitTestVisible="False" FontSize="13"/>
       <TextBox x:Name="folder" Background="Transparent" BorderThickness="0" Foreground="#ECF2F4" CaretBrush="White" FontSize="13" VerticalContentAlignment="Center" Padding="0" AutomationProperties.Name="Game folder"/>
      </Grid>
     </DockPanel>
    </Border>
    <Button x:Name="pick" Grid.Column="2" Content="Browse" Margin="0,0,14,0" Height="42"/>
    <Button x:Name="play" Grid.Column="3" Background="{StaticResource Mint}" Foreground="#08241D" FontSize="16" Height="46">
     <StackPanel Orientation="Horizontal"><Path Fill="#08241D" Data="M0 0 L11 7 L0 14 Z" VerticalAlignment="Center" Margin="0,0,10,0"/><TextBlock Text="Play"/></StackPanel>
    </Button>
   </Grid>
  </Border>
 </Grid>
 </Border>
</Window>
'@
$f=[Windows.Markup.XamlReader]::Parse($xaml)
foreach($name in 'surface','adapter','monitor','sky','minus','exitButton','dragArea','hint','titleText','kicker','scroll','picture','tools','lab','folder','pick','play','placeholder','status','light','homeNav','imageNav','toolsNav','labNav'){
    Set-Variable -Name $name -Value $f.FindName($name)
}
$quick=$f.FindName('home')
$components=$f.FindName('components')
$componentsNav=$f.FindName('componentsNav')
$bounds=[Windows.SystemParameters]::WorkArea
$scale=[math]::Min(1.0,[math]::Min(($bounds.Width-12)/1060,($bounds.Height-12)/568))
$f.Width=[math]::Round(1060*$scale)
$f.Height=[math]::Min(704*$scale,$bounds.Height-12)
$surface.LayoutTransform=[Windows.Media.ScaleTransform]::new($scale,$scale)
$dragArea.Add_MouseLeftButtonDown({if($_.LeftButton -eq 'Pressed'){$f.DragMove()}})
$minus.Add_Click({$f.WindowState='Minimized'})
$exitButton.Add_Click({$f.Close()})
$skyFile=Join-Path $PSScriptRoot 'aurora-sky.png'
if(Test-Path -LiteralPath $skyFile){
    $sky.Source=[Windows.Media.Imaging.BitmapImage]::new([uri]$skyFile)
}
$adapter.Text='Windows 11'
$monitor.Text='Display unavailable'
try{
    $gpu=Get-CimInstance Win32_VideoController | Where-Object CurrentHorizontalResolution | Sort-Object CurrentHorizontalResolution -Descending | Select-Object -First 1
    if($gpu){
        $adapter.Text=$gpu.Name
        $monitor.Text="$($gpu.CurrentHorizontalResolution) x $($gpu.CurrentVerticalResolution)   /   $($gpu.CurrentRefreshRate) Hz"
    }
}catch{}
function Heading($panel,$caption){
    $label=[Windows.Controls.TextBlock]::new()
    $label.Style=$f.Resources['Caption']
    $label.Text=$caption
    $label.Margin='0,8,0,12'
    [void]$panel.Children.Add($label)
}
function Row($panel,$title,$description,$widget){
    $line=[Windows.Controls.Border]::new()
    $line.BorderBrush='#2C3239'
    $line.BorderThickness='0,1,0,0'
    $line.MinHeight=74
    $line.Padding='0,10,0,10'
    $group=[Windows.Controls.DockPanel]::new()
    $line.Child=$group
    $widget.VerticalAlignment='Center'
    [Windows.Automation.AutomationProperties]::SetName($widget,$title)
    [Windows.Controls.DockPanel]::SetDock($widget,'Right')
    [void]$group.Children.Add($widget)
    $labels=[Windows.Controls.StackPanel]::new()
    $labels.VerticalAlignment='Center'
    $labels.Margin='0,0,16,0'
    $label=[Windows.Controls.TextBlock]::new()
    $label.Text=$title
    $label.FontWeight='SemiBold'
    $label.FontSize=15
    $sub=[Windows.Controls.TextBlock]::new()
    $sub.Margin='0,4,0,0'
    $sub.Text=$description
    $widget.Tag=$sub
    $sub.FontSize=13
    $sub.Foreground=$f.Resources['Dim']
    $sub.TextWrapping='Wrap'
    [void]$labels.Children.Add($label)
    [void]$labels.Children.Add($sub)
    [void]$group.Children.Add($labels)
    [void]$panel.Children.Add($line)
    $widget.Add_IsEnabledChanged({$this.Parent.Opacity=if($this.IsEnabled){1.0}else{0.55}})
    return $widget
}
function Choice($panel,$title,$description,$options){
    $control=[Windows.Controls.ListBox]::new()
    foreach($option in $options){[void]$control.Items.Add($option)}
    $control.SelectedIndex=0
    Row $panel $title $description $control
}
function SwitchRow($title,$description){
    Row $lab $title $description ([Windows.Controls.CheckBox]::new())
}
function ActionRow($title,$description,$action){
    $button=[Windows.Controls.Button]::new()
    $button.Content=$action
    $button.MinWidth=150
    Row $tools $title $description $button
}
Heading $quick 'QUICK SETTINGS'
$consoleBox=Choice $quick 'Console profile' 'Series X favors detail. Series S uses less video memory.' @('Series X','Series S')
$resolution=Choice $quick 'Resolution' 'Output resolution, matching F10. Restart to apply.' @('3840x2160','2560x1440','1920x1080','1664x936','1280x720')
$renderPresets=@('Native','Ultra Quality','Quality','Balanced','Performance','Ultra Performance')
$mode=Choice $quick 'Render resolution' 'Render scale, matching F10.' $renderPresets
$mode.SelectedItem='Quality'
$up=Choice $quick 'Upscaler' 'XeSS requires Intel components. Review them in Components.' @('FSR','XeSS')
$fg=Choice $quick 'Frame generation' 'Off shows only frames rendered by the game.' @('Off','XeSS 2x','FSR 2x')
$rate=Choice $quick 'Frame rate limit' 'Caps game FPS before frame generation.' @('30','60','Uncapped')
Heading $picture 'IMAGE QUALITY'
$outputMode=Choice $picture 'Aurora output' 'Highlights softens bright clipping. Experimental, may dim whites.' @('Original','Highlights')
$xeClarity=Choice $picture 'XeSS clarity' 'Sharpen scene details after upscaling. Edge detail is experimental. Restart to apply.' @('Off','Subtle','Natural','Crisp','Edge detail')
$clarity=Choice $picture 'FSR sharpening' 'Available when FSR is the selected upscaler.' @('Original','Crisp','Soft','Off')
$af=Choice $picture 'Texture filtering' 'Improve surface detail at shallow viewing angles.' @('Profile','8x','16x','4x')
$distance=Choice $picture 'Object distance' 'Higher distance can increase rendering cost.' @('Profile','1.5')
$reflection=Choice $picture 'Reflections' 'Request higher reflection quality where supported.' @('Profile','High')
Heading $lab 'EXPERIMENTAL SETTINGS'
$orbitRenderer=SwitchRow 'Orbit renderer (experimental)' 'Try the Orbit compatibility path. Off uses the standard renderer. Restart the game to apply.'
$detail=SwitchRow 'Texture detail' 'Adjust texture mip bias. Check fine edges for shimmer.'
$pairedScene=SwitchRow 'XeSS paired output' 'Draw both SDR scene textures together. Requires XeSS 2x. Restart to apply.'
$cadence=SwitchRow 'FSR 2x timing' 'Filter isolated timing spikes. Requires FSR 2x frame generation.'
$pacing=SwitchRow 'Short CPU waits' 'Try this pacing option with frame generation off.'
$preload=SwitchRow 'Pipeline learning' 'Prepare graphics pipelines that caused stalls on earlier runs. Restart to apply.'
$xclCompile=SwitchRow 'XCL compile lanes' 'Limit large background pipeline builds. Experimental; restart to apply.'
$dxilCompact=SwitchRow 'Compact shader encoding' 'Use smaller DXIL records. Experimental; uses a separate shader cache. Restart to apply.'
$streamLimit=SwitchRow 'Streaming headroom' 'Series X only. Limit streaming to 5,632 MB on restart. May cause texture pop-in.'
$rtReuse=SwitchRow 'Reuse RT scratch' 'Reuse temporary GPU memory between ray-tracing batches. Restart to apply.'
$shareTargets=SwitchRow 'Render pool sharing' 'Optional VRAM fallback. May tint water or grass at night. Restart to apply.'
$vram=SwitchRow 'Release idle VRAM' 'Free idle graphics memory under pressure.'
$compact=SwitchRow 'Compact GPU heaps' 'Try smaller GPU buffer allocations for VRAM pressure. Restart the game to apply.'
Heading $tools 'MODS'
$modMenu=Row $tools 'Orbit Mod Menu' 'F2 opens the menu. Car and NPC spawning, character changer, F11 flight, weapons, vehicle workshop, teleport, world and camera tools. Restart the game to apply.' ([Windows.Controls.CheckBox]::new())
Heading $tools 'SETTINGS'
$reset=ActionRow 'Restore defaults' 'Reset to recommended settings: Series X, Balanced, XeSS upscaling and 2x frame generation, Orbit renderer and memory options on. Keeps the game folder and saves.' 'Reset settings'
$choices=[ordered]@{resolution=$resolution;mode=$mode;up=$up;fg=$fg;rate=$rate;console=$consoleBox;clarity=$clarity;af=$af;distance=$distance;reflection=$reflection;outputMode=$outputMode;xeClarity=$xeClarity}
$gatherExp=SwitchRow 'Gather shader experiment' 'Register-pressure test on one shader. Experimental; restart to apply.'
$xessShared=SwitchRow 'XeSS clarity shared samples' 'Shared-memory clarity path. Experimental; restart to apply.'
$flags=[ordered]@{modMenu=$modMenu;orbitRenderer=$orbitRenderer;gatherExp=$gatherExp;xessShared=$xessShared;detail=$detail;cadence=$cadence;pacing=$pacing;preload=$preload;xclCompile=$xclCompile;dxilCompact=$dxilCompact;vram=$vram;compact=$compact;rtReuse=$rtReuse;shareTargets=$shareTargets;streamLimit=$streamLimit;pairedScene=$pairedScene}
function Update-Components {
    $components.Children.Clear()
    Heading $components 'RUNTIMES AND OPTIONAL ADD-ONS'
    foreach($item in Get-AuroraCatalog){
        $state=Get-AuroraStatus $item $PSScriptRoot
        $actions=[Windows.Controls.StackPanel]::new()
        $button=[Windows.Controls.Button]::new()
        $button.Content=if($state -like 'Present*'){'Update / repair'}elseif($item.Manual){'Get archive'}else{'Get'}
        $button.MinWidth=140
        $button.Height=35
        $button.Tag=$item.Id
        $button.Add_Click({
            if(Get-AuroraRuntime $PSScriptRoot){[void][Windows.MessageBox]::Show('Close the game before installing components.');return}
            try{
                $f.Cursor=[Windows.Input.Cursors]::Wait
                [void](Install-AuroraComponent $this.Tag $PSScriptRoot -Repair)
            }catch{[void][Windows.MessageBox]::Show($_.Exception.Message)}
            finally{$f.Cursor=$null; Update-Components}
        })
        [void]$actions.Children.Add($button)
        $links=[Windows.Controls.StackPanel]::new()
        $links.Orientation='Horizontal'
        $links.HorizontalAlignment='Center'
        foreach($kind in 'Source','Terms'){
            $link=[Windows.Controls.Button]::new()
            $link.Content=if($kind -eq 'Terms'){'License'}else{'Source'}
            $link.Background='Transparent'
            $link.Foreground=$f.Resources['Mint']
            $link.Padding='6,5'
            $link.Tag=$item.$kind
            $link.ToolTip=$item.$kind
            $link.Add_Click({Start-Process -FilePath $this.Tag})
            [void]$links.Children.Add($link)
        }
        [void]$actions.Children.Add($links)
        $message=@($item.Need,"$state  /  Offered: $($item.Version)",$item.Source,('Offline: '+($item.Files -join ', ')),$item.Manual) -ne ''
        [void](Row $components $item.Title ($message -join [Environment]::NewLine) $actions)
    }
}
$pages=@($quick,$picture,$lab,$tools,$components)
$tabs=@($homeNav,$imageNav,$labNav,$toolsNav,$componentsNav)
function Update-Picture {
    $clarity.IsEnabled=$up.SelectedItem -eq 'FSR'
    $xeClarity.IsEnabled=$up.SelectedItem -eq 'XeSS'
    $pairedScene.IsEnabled=$fg.SelectedItem -eq 'XeSS 2x'
    $cadence.IsEnabled=$fg.SelectedItem -eq 'FSR 2x'
    $streamLimit.IsEnabled=$consoleBox.SelectedItem -eq 'Series X'
    $i=[array]::IndexOf($tabs,($tabs | Where-Object IsChecked | Select-Object -First 1))
    if($i -lt 0){return}
    $kicker.Text=@('GAME PROFILE','VISUAL SETTINGS','ADVANCED','UTILITIES','INSTALLATION')[$i]
    $titleText.Text=@('Grand Theft Auto VI','Graphics','Experiments','Tools','Components')[$i]
    $mode.Tag.Text=@('Full output resolution; anti-aliasing only.','77% of output size per side.','Two thirds of output size per side.','58% of output size per side.','Half of output size per side.','One third of output size per side.')[$mode.SelectedIndex]
    $fg.Tag.Text=@('Show only frames rendered by the game.','Intel XeSS inserts one frame per rendered frame.','AMD FSR inserts one frame per rendered frame.')[$fg.SelectedIndex]
    $render="$($resolution.SelectedItem) / $($mode.SelectedItem)"
    $hint.Text=@("$render    /    $($up.SelectedItem)",'Profile uses the console defaults.','Try one change at a time to isolate its effect.','F9 shows performance. F10 opens settings.','Check the terms first. Offline paths are relative to Aurora.cmd.')[$i]
}
foreach($tab in $tabs){
    $tab.Add_Checked({
        if($componentsNav.IsChecked){Update-Components}
        for($j=0;$j -lt $tabs.Length;$j++){
            $pages[$j].Visibility=if($tabs[$j].IsChecked){'Visible'}else{'Collapsed'}
        }
        $scroll.ScrollToTop()
        Update-Picture
    })
}
foreach($control in @($resolution,$mode,$up,$fg,$consoleBox)){$control.Add_SelectionChanged({Update-Picture})}
function Set-RecommendedDefaults {
    foreach($control in $choices.Values){$control.SelectedIndex=0}
    foreach($control in $flags.Values){$control.IsChecked=$false}
    $consoleBox.SelectedItem='Series X'
    $mode.SelectedItem='Balanced'
    $up.SelectedItem='XeSS'
    $fg.SelectedItem='XeSS 2x'
    foreach($control in @($orbitRenderer,$preload,$xclCompile,$dxilCompact,$rtReuse,$vram,$shareTargets)){$control.IsChecked=$true}
}
$reset.Add_Click({
    if($Smoke){
        foreach($control in $choices.Values){$control.SelectedIndex=0}
        $mode.SelectedItem='Quality'
        foreach($control in $flags.Values){$control.IsChecked=$false}
    }else{Set-RecommendedDefaults}
    $homeNav.IsChecked=$true
})
$ini=Join-Path $PSScriptRoot 'jaxe.ini'
$statePath=Join-Path $PSScriptRoot 'aurora-settings.json'
function Save-Preferences {
    $state=[ordered]@{renderPresetVersion=2}
    foreach($key in $choices.Keys){$state[$key]=$choices[$key].SelectedIndex}
    foreach($key in $flags.Keys){$state[$key]=$flags[$key].IsChecked}
    $state.folder=$folder.Text
    $tmp="$statePath.$([guid]::NewGuid()).tmp"
    $state | ConvertTo-Json | Set-Content -LiteralPath $tmp -Encoding UTF8
    if(Test-Path -LiteralPath $statePath){[IO.File]::Replace($tmp,$statePath,"$statePath.bak")}
    else{[IO.File]::Move($tmp,$statePath)}
}
function Restore-Preferences {
    if(!(Test-Path -LiteralPath $statePath)){return}
    try{$state=Get-Content -LiteralPath $statePath -Raw -Encoding UTF8 | ConvertFrom-Json}catch{return}
    if($state.renderPresetVersion -ne 2 -and $state.mode -is [int] -and $state.mode -ge 0 -and $state.mode -lt 5){
        $oldMode=[int]$state.mode
        $state | Add-Member -Force NoteProperty resolution $(if($oldMode -eq 1){1}else{0})
        $state.mode=@(2,0,3,1,4)[$oldMode]
    }
    foreach($key in $choices.Keys){
        $index=$state.$key
        if(($index -is [int] -or $index -is [long]) -and $index -ge 0 -and $index -lt $choices[$key].Items.Count){
            $choices[$key].SelectedIndex=[int]$index
        }
    }
    foreach($key in $flags.Keys){if($state.$key -is [bool]){$flags[$key].IsChecked=$state.$key}}
    if($state.folder -is [string]){$folder.Text=$state.folder}
}
function Update-Location {
    $light.Fill='#F8C76A'
    $placeholder.Visibility=if($folder.Text){'Collapsed'}else{'Visible'}
    if(!$folder.Text){$status.Text='Select game folder';return}
    try{
        $game=Resolve-OrbitGame $folder.Text
        if($game.TitleId -eq '00000000'){$status.Text='Missing title ID';return}
        $light.Fill=$f.Resources['Mint']
        $status.Text='Ready to play'
    }catch{$status.Text='Check game folder'}
}
$folder.Add_TextChanged({
    $placeholder.Visibility=if($folder.Text){'Collapsed'}else{'Visible'}
    $light.Fill='#F8C76A'
    $status.Text=if($folder.Text){'Enter to verify'}else{'Select game folder'}
})
$folder.Add_LostKeyboardFocus({Update-Location})
$folder.Add_KeyDown({if($_.Key -eq 'Return'){Update-Location}})
if(Test-Path -LiteralPath $ini){
    foreach($line in Get-Content -LiteralPath $ini -Encoding UTF8){
        if($line -match '^GameDir=(.+)$'){$folder.Text=$Matches[1]}
    }
}
if(!$Smoke){
    if(!(Test-Path -LiteralPath $statePath)){Set-RecommendedDefaults}
    Restore-Preferences
    $f.Add_Closing({try{Save-Preferences}catch{[void][Windows.MessageBox]::Show("Could not save launcher preferences. $($_.Exception.Message)")}})
}
Update-Location
Update-Picture
$pick.Add_Click({
    $dialog=New-Object Windows.Forms.FolderBrowserDialog
    $dialog.ShowNewFolderButton=$false
    $dialog.Description='Select the GTA VI folder containing game_scarlett_master.exe'
    try{
        if($dialog.ShowDialog() -eq 'OK'){
            $folder.Text=$dialog.SelectedPath
            Update-Location
        }
    }catch{[void][Windows.Forms.MessageBox]::Show($_.Exception.Message)}
    finally{$dialog.Dispose()}
})
function Save-Profile {
    $game=Resolve-OrbitGame $folder.Text
    if($game.TitleId -eq '00000000'){
        $answer=[Windows.Forms.MessageBox]::Show('No usable title ID. Saves use data/00000000 and storage may fail. Restore the original MicrosoftGame.Config beside the EXE for normal saves. Continue anyway?', 'Game configuration missing','YesNo','Warning','Button2')
        if($answer -ne 'Yes'){throw 'Launch canceled. No profile changes saved.'}
    }
    $folder.Text=$game.Dir
    Update-Location
    $lines=@()
    if(Test-Path -LiteralPath $ini){$lines=@(Get-Content -LiteralPath $ini -Encoding UTF8)}
    $values=[ordered]@{
        GameDir=$folder.Text; SmoothOnce='5'; ModMenu='Off'; Mods=$(if($modMenu.IsChecked){'On'}else{'Off'}); Multiplayer='Off'
        Kerosene='Off'; CrashReports='Off'; CacheDir=(Join-Path $PSScriptRoot 'shader-cache')
        Profile='High end'; Compile='Smooth'; Console=$consoleBox.SelectedItem; Ultrawide='Off'
        Resolution=@('4K','1440p','1080p','936p','720p')[$resolution.SelectedIndex]
        UpscaleQuality=[string]$mode.SelectedItem
        D_lod_scale=$distance.SelectedItem; D_reflection_quality=$(if($reflection.SelectedIndex){'high'}else{'Profile'})
        D_upscaler_sharpening=$(if($up.SelectedItem -eq 'FSR'){@('0.3','0.4','0.2','off')[$clarity.SelectedIndex]}else{'Profile'})
        Upscaler=$up.SelectedItem; FrameGen=$fg.SelectedItem; FrameRate=$rate.SelectedItem
        FsrVersion='3.1 (FSR 3)'; Overlay='Off'
        AntiLag=$(if($fg.SelectedIndex -eq 1){'Off'}else{'On'})
    }
    $tmp="$ini.$([guid]::NewGuid()).tmp"
    Update-Ini $lines $values | Set-Content -LiteralPath $tmp -Encoding UTF8
    if(Test-Path -LiteralPath $ini){
        [IO.File]::Replace($tmp,$ini,"$ini.bak")
    }else{[IO.File]::Move($tmp,$ini)}
}
function Set-Experiments($benchmark){
    $env:ORBIT_RENDERER=if($orbitRenderer.IsChecked -and !$benchmark){'orbit'}else{'jaxe'}
    $env:AURORA_XESS_CLARITY=if($up.SelectedItem -eq 'XeSS' -and !$benchmark){@('off','subtle','natural','crisp','natural')[$xeClarity.SelectedIndex]}else{'off'}
    $env:AURORA_XESS_DIRECTIONAL=if($up.SelectedItem -eq 'XeSS' -and $xeClarity.SelectedItem -eq 'Edge detail' -and !$benchmark){'1'}else{'0'}
    $env:AURORA_XEFG_PAIRED_SCENE=if($pairedScene.IsChecked -and $fg.SelectedItem -eq 'XeSS 2x' -and !$benchmark){'1'}else{'0'}
    $env:AURORA_TRACE_GPU='0'
    $env:AURORA_OUTPUT=if($outputMode.SelectedItem -eq 'Highlights' -and !$benchmark){'highlights'}else{'original'}
    $env:AURORA_STREAM_LIMIT=if($streamLimit.IsChecked -and $consoleBox.SelectedItem -eq 'Series X' -and !$benchmark){'1'}else{'0'}
    $env:AURORA_RT_REUSE=if($rtReuse.IsChecked -and !$benchmark){"1"}else{"0"}
    $env:AURORA_SHARE_POOL=if($shareTargets.IsChecked -and !$benchmark){"1"}else{"0"}
    $env:AURORA_COMPACT=if($compact.IsChecked -and !$benchmark){"1"}else{"0"}
    $env:AURORA_VRAM=if($vram.IsChecked -and !$benchmark){"1"}else{"0"}
    $env:AURORA_PRELOAD=if($preload.IsChecked -and !$benchmark){"1"}else{"0"}
    $env:AURORA_XCL_COMPILE=if($xclCompile.IsChecked -and !$benchmark){'1'}else{'0'}
    $env:ORBIT_GATHER3_SINK_HANDLES=if($gatherExp.IsChecked -and !$benchmark){'1'}else{'0'}
    $env:ORBIT_GATHER3_SINK_INTEGER=if($gatherExp.IsChecked -and !$benchmark){'1'}else{'0'}
    $env:ORBIT_XESS_CLARITY_SHARED=if($xessShared.IsChecked -and !$benchmark){'1'}else{'0'}
    $env:AURORA_DXIL_COMPACT=if($dxilCompact.IsChecked -and !$benchmark){'1'}else{'0'}
    $env:AURORA_PACING=if($pacing.IsChecked -and !$benchmark){"1"}else{"0"}
    $env:AURORA_FSR_CADENCE=if($cadence.IsChecked -and $fg.SelectedItem -eq 'FSR 2x' -and !$benchmark){'1'}else{'0'}
    $env:AURORA_AF=if($benchmark){'1'}else{@('1','8','16','4')[$af.SelectedIndex]}
    $env:AURORA_DETAIL=if($detail.IsChecked -and !$benchmark){"1"}else{"0"}
}
function Run-Aurora {
    try{
        $scriptPath=Join-Path $PSScriptRoot 'jaxe.ps1'
        if(Get-AuroraRuntime $PSScriptRoot){throw 'Close the running game first.'}
        if(!(Test-Path -LiteralPath $scriptPath)){throw 'Extract the full archive first.'}
        if(!$folder.Text){
            $pick.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Button]::ClickEvent))
            if(!$folder.Text){return}
        }
        Set-OrbitModMenu -Root $PSScriptRoot -Enabled ([bool]$modMenu.IsChecked)
        Save-Profile
        $arguments='-NoProfile -File "'+$scriptPath+'" -NoGui'
        Set-Experiments $false
        Start-Process -FilePath "$PSHOME\powershell.exe" -WorkingDirectory $PSScriptRoot -ArgumentList $arguments
        $f.Close()
    }catch{
        [void][Windows.Forms.MessageBox]::Show($_.Exception.Message)
    }
}
$play.Add_Click({Run-Aurora})
if($Smoke){
    Set-Experiments $false
    if($env:AURORA_XCL_COMPILE -ne '0'){throw 'XCL compile lanes must default off'}
    $timingNames='AURORA_PACING','AURORA_FSR_CADENCE','AURORA_XEFG_PAIRED_SCENE','AURORA_XESS_CLARITY'
    $timingBefore=@{}
    foreach($name in $timingNames){$timingBefore[$name]=[Environment]::GetEnvironmentVariable($name)}
    if($orbitRenderer.IsChecked -or $env:ORBIT_RENDERER -cne 'jaxe'){throw 'Orbit renderer must default off'}
    $orbitRenderer.IsChecked=$true
    Set-Experiments $false
    if($env:ORBIT_RENDERER -cne 'orbit'){throw 'Orbit renderer switch failed'}
    foreach($name in $timingNames){if([Environment]::GetEnvironmentVariable($name) -ne $timingBefore[$name]){throw "Orbit renderer changed $name"}}
    Set-Experiments $true
    if($env:ORBIT_RENDERER -cne 'jaxe'){throw 'Orbit renderer leaked into benchmark route'}
    $orbitRenderer.IsChecked=$false
    Set-Experiments $false
    if($env:ORBIT_RENDERER -cne 'jaxe'){throw 'Orbit renderer remained active after disabling'}
    Write-Output 'Verified Orbit renderer opt-in, legacy default and benchmark exclusion'
    $xclCompile.IsChecked=$true
    Set-Experiments $false
    if($env:AURORA_XCL_COMPILE -ne '1'){throw 'XCL compile lanes switch failed'}
    foreach($name in $timingNames){if([Environment]::GetEnvironmentVariable($name) -ne $timingBefore[$name]){throw "XCL compile lanes changed $name"}}
    Set-Experiments $true
    if($env:AURORA_XCL_COMPILE -ne '0'){throw 'XCL compile lanes leaked into benchmark route'}
    $xclCompile.IsChecked=$false
    Set-Experiments $false
    Write-Output 'Verified XCL compile lanes toggle without changing pacing or reconstruction controls'
    if($env:AURORA_DXIL_COMPACT -ne '0'){throw 'Compact shader encoding must default off'}
    $dxilCompact.IsChecked=$true
    Set-Experiments $false
    if($env:AURORA_DXIL_COMPACT -ne '1'){throw 'Compact shader encoding switch failed'}
    foreach($name in $timingNames){if([Environment]::GetEnvironmentVariable($name) -ne $timingBefore[$name]){throw "Compact shader encoding changed $name"}}
    Set-Experiments $true
    if($env:AURORA_DXIL_COMPACT -ne '0'){throw 'Compact shader encoding leaked into benchmark route'}
    $dxilCompact.IsChecked=$false
    Set-Experiments $false
    Write-Output 'Verified compact shader encoding toggle without changing pacing or reconstruction controls'
    if($env:AURORA_TRACE_GPU -ne '0'){throw 'Profiling enabled in Play'}
    if($env:AURORA_VRAM -ne '0'){throw 'Pressure control must default off'}
    if($env:AURORA_STREAM_LIMIT -ne '0'){throw 'Streaming change must be opt-in'}
    $streamLimit.IsChecked=$true
    Set-Experiments $false
    if($env:AURORA_STREAM_LIMIT -ne '1' -or $env:AURORA_TRACE_GPU -ne '0'){throw 'Series X streaming limit should work without profiling'}
    Set-Experiments $true
    if($env:AURORA_STREAM_LIMIT -ne '0'){throw 'Benchmark should use baseline streaming'}
    $consoleBox.SelectedIndex=1
    Set-Experiments $false
    if($streamLimit.IsEnabled -or $env:AURORA_STREAM_LIMIT -ne '0'){throw 'Streaming limit applied to Series S'}
    $consoleBox.SelectedIndex=0
    $streamLimit.IsChecked=$false
    Set-Experiments $false
    if($env:AURORA_OUTPUT -ne 'original'){throw 'Output must default to Original'}
    $outputMode.SelectedIndex=1
    Set-Experiments $false
    if($env:AURORA_OUTPUT -ne 'highlights'){throw 'Output selection failed'}
    Set-Experiments $true
    if($env:AURORA_OUTPUT -ne 'original'){throw 'Benchmark should use Original'}
    if($env:AURORA_AF -ne '1'){throw 'AF default'}
    $af.SelectedIndex=3
    Set-Experiments $false
    if($env:AURORA_AF -ne '4'){throw 'AF 4'}
    $af.SelectedIndex=1
    Set-Experiments $false
    if($env:AURORA_AF -ne '8'){throw 'AF 8'}
    $af.SelectedIndex=2
    $distance.SelectedIndex=1
    $reflection.SelectedIndex=1
    $fg.SelectedIndex=2
    $cadence.IsChecked=$true
    Set-Experiments $false
    if($pairedScene.IsEnabled -or $pairedScene.IsChecked -or $env:AURORA_XEFG_PAIRED_SCENE -ne '0'){throw 'Paired scene must default off'}
    $pairedScene.IsChecked=$true
    Set-Experiments $false
    if($env:AURORA_XEFG_PAIRED_SCENE -ne '0'){throw 'Paired scene leaked into FSR generation'}
    if(!$cadence.IsEnabled -or $env:AURORA_FSR_CADENCE -ne '1'){throw 'FSR cadence'}
    Set-Experiments $true
    if($env:AURORA_FSR_CADENCE -ne '0'){throw 'Benchmark cadence'}
    $fg.SelectedIndex=1
    Set-Experiments $false
    if($cadence.IsEnabled -or $env:AURORA_FSR_CADENCE -ne '0'){throw 'XeSS cadence'}
    if(!$pairedScene.IsEnabled -or $env:AURORA_XEFG_PAIRED_SCENE -ne '1'){throw 'XeSS paired output unavailable'}
    Set-Experiments $true
    if($env:AURORA_XEFG_PAIRED_SCENE -ne '0'){throw 'Benchmark enabled paired output'}
    $fg.SelectedIndex=0
    Set-Experiments $false
    if($pairedScene.IsEnabled -or $env:AURORA_XEFG_PAIRED_SCENE -ne '0'){throw 'Paired scene leaked into FG off'}
    if($env:AURORA_COMPACT -ne '0'){throw 'Compact heaps must default off'}
    if($env:AURORA_RT_REUSE -ne '0' -or $env:AURORA_SHARE_POOL -ne '0'){throw 'Memory experiments must default off'}
    $rtReuse.IsChecked=$true
    Set-Experiments $false
    if($env:AURORA_RT_REUSE -ne '1' -or $env:AURORA_SHARE_POOL -ne '0'){throw 'RT toggle affected sharing'}
    $shareTargets.IsChecked=$true
    Set-Experiments $false
    if($env:AURORA_SHARE_POOL -ne '1'){throw 'Render pool switch failed'}
    Set-Experiments $true
    if($env:AURORA_RT_REUSE -ne '0' -or $env:AURORA_SHARE_POOL -ne '0'){throw 'Memory experiments leaked into benchmark'}
    $rtReuse.IsChecked=$false
    $shareTargets.IsChecked=$false
    $compact.IsChecked=$true
    Set-Experiments $false
    if($env:AURORA_COMPACT -ne '1'){throw 'Compact heap switch failed'}
    Set-Experiments $true
    if($env:AURORA_COMPACT -ne '0'){throw 'Compact heaps enabled in benchmark'}
    $compact.IsChecked=$false
    $vram.IsChecked=$true
    Set-Experiments $false
    if($env:AURORA_AF -ne '16' -or $env:AURORA_VRAM -ne '1'){throw 'Pressure control failed'}
    Set-Experiments $true
    if($env:AURORA_AF -ne '1' -or $env:AURORA_VRAM -ne '0'){throw 'Benchmark should use baseline memory settings'}
    $vram.IsChecked=$false
    $folder.Text=Join-Path $PSScriptRoot 'Fixture Game'
    $modMenu.IsChecked=$true
    Save-Profile
    if((Get-Content -LiteralPath $ini) -notcontains 'Mods=On'){throw 'Menu toggle did not enable plugin loading'}
    $modMenu.IsChecked=$false
    Save-Profile
    if((Get-Content -LiteralPath $ini) -notcontains 'Mods=Off'){throw 'Menu toggle did not disable plugin loading'}
    $rate.SelectedIndex=2
    $mode.SelectedIndex=1
    $clarity.SelectedIndex=1
    Save-Profile
    $written=Get-Content -LiteralPath $ini
    foreach($expect in 'FrameRate=Uncapped','D_lod_scale=1.5','D_reflection_quality=high','Resolution=4K','UpscaleQuality=Ultra Quality','D_upscaler_sharpening=0.4','FrameGen=Off'){
        if($written -notcontains $expect){throw "Missing setting $expect"}
    }
    foreach($preset in $renderPresets){
        $mode.SelectedItem=$preset
        Save-Profile
        if((Get-Content -LiteralPath $ini) -notcontains "UpscaleQuality=$preset"){throw "F10 preset missing: $preset"}
    }
    $mode.SelectedItem='Ultra Quality'
    $up.SelectedIndex=1
    Save-Profile
    if($clarity.IsEnabled -or (Get-Content -LiteralPath $ini) -notcontains 'D_upscaler_sharpening=Profile'){throw 'FSR setting leaked to XeSS'}
    if(!$xeClarity.IsEnabled -or $xeClarity.SelectedIndex -ne 0){throw 'XeSS clarity must default off'}
    $xeClarity.SelectedItem='Natural'
    Set-Experiments $false
    if($env:AURORA_XESS_CLARITY -ne 'natural' -or $env:AURORA_XESS_DIRECTIONAL -ne '0'){throw 'XeSS clarity selection failed'}
    $xeClarity.SelectedItem='Edge detail'
    Set-Experiments $false
    if($env:AURORA_XESS_CLARITY -ne 'natural' -or $env:AURORA_XESS_DIRECTIONAL -ne '1'){throw 'XeSS edge detail selection failed'}
    Set-Experiments $true
    if($env:AURORA_XESS_CLARITY -ne 'off' -or $env:AURORA_XESS_DIRECTIONAL -ne '0'){throw 'Clarity enabled in benchmark'}
    $xeClarity.SelectedItem='Natural'
    $mode.SelectedItem='Performance'
    foreach($engine in 'XeSS','FSR'){
        $up.SelectedItem=$engine
        Save-Profile
        $written=Get-Content -LiteralPath $ini
        foreach($expected in 'Resolution=4K','UpscaleQuality=Performance',"Upscaler=$engine",'FrameRate=Uncapped','FrameGen=Off','D_lod_scale=1.5','D_reflection_quality=high'){
            if($written -notcontains $expected){throw "Performance preset missing $expected"}
        }
    }
    $xeClarity.SelectedItem='Edge detail'
    Set-Experiments $false
    if($xeClarity.IsEnabled -or $env:AURORA_XESS_CLARITY -ne 'off' -or $env:AURORA_XESS_DIRECTIONAL -ne '0'){throw 'XeSS clarity leaked into FSR'}
    $xeClarity.SelectedItem='Natural'
    $af.SelectedIndex=0
    $distance.SelectedIndex=0
    $reflection.SelectedIndex=0
    $rate.SelectedIndex=0
    $mode.SelectedItem='Quality'
    $clarity.SelectedIndex=0
    $up.SelectedIndex=0
    Save-Profile
    $mode.SelectedIndex=2
    $detail.IsChecked=$true
    $orbitRenderer.IsChecked=$true
    Save-Preferences
    $xeClarity.SelectedIndex=0
    $outputMode.SelectedIndex=0
    $mode.SelectedIndex=0
    $detail.IsChecked=$false
    $pairedScene.IsChecked=$false
    $orbitRenderer.IsChecked=$false
    Restore-Preferences
    if(!$orbitRenderer.IsChecked){throw 'Orbit renderer preference lost'}
    if(!$pairedScene.IsChecked){throw 'Paired output preference lost'}
    if($xeClarity.SelectedItem -ne 'Natural'){throw 'XeSS clarity preference lost'}
    if($outputMode.SelectedIndex -ne 1){throw 'Output preference lost'}
    if($mode.SelectedIndex -ne 2 -or !$detail.IsChecked){throw 'Settings restore failed'}
    $mode.SelectedIndex=0
    $detail.IsChecked=$false
    $folder.Text=''
    Update-Location
    if($status.Text -ne 'Select game folder'){throw 'Empty game path not detected'}
    $folder.Text=Join-Path $PSScriptRoot 'Fixture Game'
    Update-Location
    if($status.Text -ne 'Ready to play'){throw 'Fixture not detected'}
    $reset.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Button]::ClickEvent))
    if($xeClarity.SelectedIndex -ne 0){throw 'XeSS clarity reset failed'}
    if($outputMode.SelectedIndex -ne 0){throw 'Output reset failed'}
    if($pairedScene.IsChecked){throw 'Paired output reset failed'}
    if($orbitRenderer.IsChecked){throw 'Orbit renderer reset failed'}
    if($cadence.IsChecked -or !$folder.Text){throw 'Reset did not preserve the game folder or clear flags'}
    $mode.SelectedIndex=1
    if($mode.Tag.Text -notlike '77%*'){throw 'Output description did not update'}
    $mode.SelectedIndex=0
    # The preview substitutes example display strings after validating the fixture.
    $folder.Text='E:\Games\Grand Theft Auto VI'
    $status.Text='Ready to play'
    $light.Fill=$f.Resources['Mint']
    $adapter.Text='AMD Radeon RX 7800 XT'
    $monitor.Text='3840 x 2160   /   188 Hz'
    $f.Width=1060
    $f.Height=704
    $surface.LayoutTransform=[Windows.Media.Transform]::Identity
    $f.Show()
    foreach($tab in $tabs){
        $tab.IsChecked=$true
        $f.UpdateLayout()
        if($pages[[array]::IndexOf($tabs,$tab)].Visibility -ne 'Visible'){throw 'Navigation failed'}
        foreach($density in 1,1.5){
            $bitmap=[Windows.Media.Imaging.RenderTargetBitmap]::new([int]($surface.ActualWidth*$density),[int]($surface.ActualHeight*$density),96*$density,96*$density,[Windows.Media.PixelFormats]::Pbgra32)
            $bitmap.Render($surface)
            $png=[Windows.Media.Imaging.PngBitmapEncoder]::new()
            $png.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($bitmap))
            $file=[IO.File]::Create((Join-Path $PSScriptRoot ("preview-"+$tab.Name+"-"+[int](100*$density)+".png")))
            try{$png.Save($file)}finally{$file.Dispose()}
        }
    }
    $f.Height=568
    $f.UpdateLayout()
    if($play.ActualHeight -lt 40 -or $scroll.ViewportHeight -lt 200){throw 'Compact layout clipped'}
    $f.Close()
    return
}
[void]$f.ShowDialog()
