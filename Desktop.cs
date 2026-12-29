using System;
using System.IO;
using System.Diagnostics;
using System.Windows.Forms;
using System.Drawing;
using System.Runtime.InteropServices;
using Microsoft.Web.WebView2.WinForms;
using Microsoft.Web.WebView2.Core;
class Desktop:Form {
 [DllImport("user32.dll")] static extern bool ReleaseCapture();
 [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr h,int m,IntPtr w,IntPtr l);
 [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
 [DllImport("dwmapi.dll")] static extern int DwmSetWindowAttribute(IntPtr h,int n,ref int v,int len);
 readonly WebView2 web=new WebView2();
 Process engine;
 bool busy;
 string origin;
 static string home=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"iFlow");
 [STAThread] static void Main(){
 bool first;
 using(var mutex=new System.Threading.Mutex(true,@"Local\iFlow.Desktop",out first)){
 if(!first){MessageBox.Show("iFlow is already open. Check the taskbar.","iFlow");return;}
 SetProcessDPIAware();Application.EnableVisualStyles();Application.Run(new Desktop());}}
 Desktop(){
 Text="iFlow";Icon=Icon.ExtractAssociatedIcon(Application.ExecutablePath);
 FormBorderStyle=FormBorderStyle.None;StartPosition=FormStartPosition.CenterScreen;
 MinimumSize=new Size(850,610);Size=new Size(Math.Min(1260,Screen.PrimaryScreen.WorkingArea.Width-30),Math.Min(812,Screen.PrimaryScreen.WorkingArea.Height-35));
 BackColor=Color.FromArgb(24,24,24);Padding=new Padding(2);web.Dock=DockStyle.Fill;web.DefaultBackgroundColor=BackColor;Controls.Add(web);
 Shown+=Open;
 FormClosing+=(s,e)=>{if(busy&&e.CloseReason==CloseReason.UserClosing){e.Cancel=true;WindowState=FormWindowState.Minimized;}};
 FormClosed+=(s,e)=>{if(engine!=null&&!engine.HasExited)engine.Kill();};
 }
 protected override void WndProc(ref Message m){
 base.WndProc(ref m);
 if(m.Msg==132 && WindowState==FormWindowState.Normal){var p=PointToClient(Cursor.Position);int x=p.X<5?0:p.X>=Width-5?2:1,y=p.Y<5?0:p.Y>=Height-5?2:1;
 if(x!=1||y!=1)m.Result=(IntPtr)new int[]{13,12,14,10,1,11,16,15,17}[y*3+x];}}
 async void Open(object sender,EventArgs args){
 try{
 int round=2;DwmSetWindowAttribute(Handle,33,ref round,4);
 Directory.CreateDirectory(home);
 engine=Process.Start(new ProcessStartInfo(Path.Combine(Application.StartupPath,"iflow-engine.exe")){UseShellExecute=false,CreateNoWindow=true,RedirectStandardOutput=true});
 var url=await engine.StandardOutput.ReadLineAsync();
 origin=new Uri(url).GetLeftPart(UriPartial.Authority)+"/";
 var env=await CoreWebView2Environment.CreateAsync(null,Path.Combine(home,"WebView"));
 await web.EnsureCoreWebView2Async(env);
 var w=web.CoreWebView2;
 w.Settings.AreDefaultContextMenusEnabled=false;w.Settings.IsStatusBarEnabled=false;
 w.NavigationStarting+=(s,e)=>{e.Cancel=!e.Uri.StartsWith(origin,StringComparison.Ordinal);};
 w.NewWindowRequested+=(s,e)=>{e.Handled=true;};
 w.WebMessageReceived+=MessageFromApp;
 w.Navigate(url);
 }catch(Exception e){MessageBox.Show(e.Message,"iFlow startup");Close();}}
 void MessageFromApp(object sender,CoreWebView2WebMessageReceivedEventArgs e){
 if(!e.Source.StartsWith(origin,StringComparison.Ordinal))return;
 string m=e.TryGetWebMessageAsString();
 try{
 switch(m){
 case "busy":busy=true;break;
 case "idle":busy=false;break;
 case "close":Close();break;
 case "min":WindowState=FormWindowState.Minimized;break;
 case "max":MaximizedBounds=Screen.FromControl(this).WorkingArea;WindowState=WindowState==FormWindowState.Maximized?FormWindowState.Normal:FormWindowState.Maximized;break;
 case "drag":ReleaseCapture();SendMessage(Handle,161,(IntPtr)2,IntPtr.Zero);break;
 case "github":Process.Start("https://github.com/ninerf/iFlow");break;
 case "folder":using(var d=new FolderBrowserDialog()){d.Description="Choose an import destination";if(d.ShowDialog(this)==DialogResult.OK)web.CoreWebView2.PostWebMessageAsString("folder:"+d.SelectedPath);}break;
 case "dark":case "light":File.WriteAllText(Path.Combine(home,"theme"),m);BackColor=m=="dark"?Color.FromArgb(24,24,24):Color.WhiteSmoke;break;
 case "theme":if(File.Exists(Path.Combine(home,"theme")))web.CoreWebView2.PostWebMessageAsString("theme:"+File.ReadAllText(Path.Combine(home,"theme")));break;
 default:if(m.StartsWith("export:"))using(var d=new SaveFileDialog()){d.FileName="iFlow-diagnostics-"+DateTime.Now.ToString("yyyyMMdd-HHmm")+".md";d.Filter="Markdown|*.md";if(d.ShowDialog(this)==DialogResult.OK){File.WriteAllText(d.FileName,m.Substring(7));web.CoreWebView2.PostWebMessageAsString("saved");}}break;
 }
 }catch(Exception ex){MessageBox.Show(ex.Message,"iFlow");}
 }
}
