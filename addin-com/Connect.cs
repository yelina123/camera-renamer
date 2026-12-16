using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;
using System.Windows.Forms;
using Microsoft.Win32;

namespace CameraRenamer.AddIn
{
    /// <summary>Extensibility.IDTExtensibility2（只声明需要的 5 个 DispId）。</summary>
    [ComImport]
    [Guid("B65AD801-ABAF-11D0-BB8B-00A0C90F2744")]
    [InterfaceType(ComInterfaceType.InterfaceIsIDispatch)]
    public interface IDTExtensibility2
    {
        [DispId(1)]
        void OnConnection(
            [MarshalAs(UnmanagedType.IDispatch)] object Application,
            int ConnectMode,
            [MarshalAs(UnmanagedType.IDispatch)] object AddInInst,
            ref Array custom);

        [DispId(2)]
        void OnDisconnection(int RemoveMode, ref Array custom);

        [DispId(3)]
        void OnAddInsUpdate(ref Array custom);

        [DispId(4)]
        void OnStartup(ref Array custom);

        [DispId(5)]
        void OnBeginShutdown(ref Array custom);
    }

    /// <summary>Office.IRibbonExtensibility：返回自定义功能区 XML。</summary>
    [ComImport]
    [Guid("000C0396-0000-0000-C000-000000000046")]
    [InterfaceType(ComInterfaceType.InterfaceIsIDispatch)]
    public interface IRibbonExtensibility
    {
        [DispId(1)]
        string GetCustomUI([MarshalAs(UnmanagedType.BStr)] string RibbonID);
    }

    /// <summary>
    /// PowerPoint COM 加载项：只负责在功能区放一个常驻的「相机照片工具」选项卡，
    /// 点击按钮后把当前演示文稿另存一份临时副本，再交给 camera-renamer.exe 走现有导入流程。
    /// </summary>
    [ComVisible(true)]
    [Guid("A3E5C0D4-7B61-4E8A-9F42-6D2B1C8E5A90")]
    [ProgId("CameraRenamer.AddIn")]
    [ClassInterface(ClassInterfaceType.AutoDispatch)]
    public class Connect : IDTExtensibility2, IRibbonExtensibility
    {
        private object _application;
        private static readonly object IconLock = new object();
        private static Bitmap _icon;

        public void OnConnection(object Application, int ConnectMode, object AddInInst, ref Array custom)
        {
            _application = Application;
        }

        public void OnDisconnection(int RemoveMode, ref Array custom)
        {
            _application = null;
        }

        public void OnAddInsUpdate(ref Array custom) { }

        public void OnStartup(ref Array custom) { }

        public void OnBeginShutdown(ref Array custom)
        {
            _application = null;
        }

        public string GetCustomUI(string RibbonID)
        {
            try
            {
                using (var s = Assembly.GetExecutingAssembly()
                           .GetManifestResourceStream("CameraRenamer.AddIn.customUI.xml"))
                {
                    if (s == null) return "";
                    using (var r = new StreamReader(s, Encoding.UTF8))
                    {
                        return r.ReadToEnd();
                    }
                }
            }
            catch
            {
                return "";
            }
        }

        /// <summary>Ribbon loadImage 回调：返回按钮图标（IPictureDisp）。</summary>
        public object GetImage(string imageId)
        {
            try
            {
                lock (IconLock)
                {
                    if (_icon == null)
                    {
                        using (var s = Assembly.GetExecutingAssembly()
                                   .GetManifestResourceStream("CameraRenamer.AddIn.icon-32.png"))
                        {
                            if (s == null) return null;
                            using (var tmp = new Bitmap(s))
                            {
                                _icon = new Bitmap(tmp);
                            }
                        }
                    }
                    return PictureConverter.ToPictureDisp(_icon);
                }
            }
            catch
            {
                return null;
            }
        }

        /// <summary>「导入当前演示文稿」按钮。</summary>
        public void OnImportPresentation(object control)
        {
            try
            {
                var source = BuildTempCopy();
                if (string.IsNullOrEmpty(source))
                {
                    Warn("没有打开的演示文稿，或无法读取当前文稿。");
                    return;
                }

                var exe = FindToolExe();
                if (string.IsNullOrEmpty(exe))
                {
                    Warn("找不到 camera-renamer.exe。\n\n请先打开一次「相机照片工具」，或在程序里「设置 → PowerPoint 插件」重新安装插件。");
                    return;
                }

                var psi = new ProcessStartInfo
                {
                    FileName = exe,
                    Arguments = "\"" + source + "\"",
                    WorkingDirectory = Path.GetDirectoryName(exe),
                    UseShellExecute = true,
                };
                Process.Start(psi);
            }
            catch (Exception ex)
            {
                Warn("启动导入失败：" + ex.Message);
            }
        }

        /// <summary>「打开工具」按钮。</summary>
        public void OnOpenTool(object control)
        {
            try
            {
                var exe = FindToolExe();
                if (string.IsNullOrEmpty(exe))
                {
                    Warn("找不到 camera-renamer.exe。\n\n请先打开一次「相机照片工具」，或在程序里「设置 → PowerPoint 插件」重新安装插件。");
                    return;
                }
                Process.Start(new ProcessStartInfo
                {
                    FileName = exe,
                    WorkingDirectory = Path.GetDirectoryName(exe),
                    UseShellExecute = true,
                });
            }
            catch (Exception ex)
            {
                Warn("打开主程序失败：" + ex.Message);
            }
        }

        /// <summary>
        /// 把当前演示文稿（含未保存的修改）另存为临时 pptx，返回路径；
        /// 另存失败时退回原文件路径。
        /// </summary>
        private string BuildTempCopy()
        {
            string fullName = null;
            try
            {
                if (_application == null) return null;
                dynamic app = _application;
                dynamic pres = app.ActivePresentation;
                if (pres == null) return null;

                try { fullName = pres.FullName as string; }
                catch { fullName = null; }

                CleanupOldTemp();
                string tmp = Path.Combine(
                    Path.GetTempPath(),
                    "camera-renamer-" + Guid.NewGuid().ToString("N") + ".pptx");
                try
                {
                    // PpSaveAsFileType.ppSaveAsOpenXMLPresentation = 24
                    pres.SaveCopyAs(tmp, 24);
                    if (File.Exists(tmp) && new FileInfo(tmp).Length > 0) return tmp;
                }
                catch
                {
                    try { if (File.Exists(tmp)) File.Delete(tmp); }
                    catch { }
                }
            }
            catch
            {
                // 没有打开的演示文稿等：下面退回原文件判断
            }

            if (!string.IsNullOrEmpty(fullName) && File.Exists(fullName)) return fullName;
            return null;
        }

        private static void CleanupOldTemp()
        {
            try
            {
                var cutoff = DateTime.Now.AddDays(-1);
                foreach (var f in Directory.GetFiles(Path.GetTempPath(), "camera-renamer-*.pptx"))
                {
                    try
                    {
                        if (File.GetLastWriteTime(f) < cutoff) File.Delete(f);
                    }
                    catch { }
                }
            }
            catch { }
        }

        /// <summary>主程序路径：安装/启动时写进 HKCU\Software\CameraRenamer\ExePath。</summary>
        private static string FindToolExe()
        {
            try
            {
                using (var key = Registry.CurrentUser.OpenSubKey(@"Software\CameraRenamer"))
                {
                    var value = key == null ? null : key.GetValue("ExePath") as string;
                    if (!string.IsNullOrEmpty(value) && File.Exists(value)) return value;
                }
            }
            catch { }

            try
            {
                string local = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
                string p = Path.Combine(local, "camera-renamer", "addin", "exe-path.txt");
                if (File.Exists(p))
                {
                    string value = File.ReadAllText(p).Trim();
                    if (value.Length > 0 && File.Exists(value)) return value;
                }
            }
            catch { }

            return null;
        }

        private static void Warn(string message)
        {
            try
            {
                MessageBox.Show(
                    message,
                    "相机照片工具",
                    MessageBoxButtons.OK,
                    MessageBoxIcon.Warning);
            }
            catch { }
        }
    }

    /// <summary>把 Image 转成 Office 功能区回调需要的 IPictureDisp。</summary>
    internal sealed class PictureConverter : AxHost
    {
        private PictureConverter() : base("") { }

        public static object ToPictureDisp(Image image)
        {
            return GetIPictureDispFromPicture(image);
        }
    }
}
