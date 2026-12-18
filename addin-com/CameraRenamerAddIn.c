/*
 * 相机照片工具 —— PowerPoint 原生 COM 加载项（无 .NET 依赖）
 *
 * 为什么不用 C# / .NET：
 *   1. mscoree 的托管 COM 激活在不同完整性级别、不同 .NET 版本下有不少坑
 *      （实测高完整性进程会忽略 HKCU 的 CLSID 登记；老 Win10 可能没有 .NET 4.8）；
 *   2. 原生 DLL 的登记只有一条 InprocServer32 = DLL 绝对路径，Office 从 2007 起
 *      就支持这套写法，32/64 位各放一份 DLL 即可。
 *
 * 设计：
 *   - 对象实现两个“分发接口”指针：
 *       ext  → IDTExtensibility2（OnConnection 等，DispId 1..5）
 *       rib  → IRibbonExtensibility（GetCustomUI, DispId 1；功能区回调 2..4）
 *     两个指针共用一个对象与引用计数，DllGetClassObject 按 IID 返回对应指针。
 *   - 功能区只放一个常驻选项卡「相机照片工具」，两个按钮：
 *       「导入当前演示文稿」：把当前文稿 SaveCopyAs 到 %TEMP% 临时副本，
 *                             再启动 camera-renamer.exe <副本路径>，复用现有导入流程；
 *       「打开工具」：启动 camera-renamer.exe。
 *   - 所有入口都有异常/失败保护，最坏情况是按钮无反应 + 弹框提示，不影响 PowerPoint。
 */

#define UNICODE
#define _UNICODE
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <objbase.h>
#include <oleauto.h>
#include <olectl.h>
#include <shellapi.h>
#include <stddef.h>
#include <string.h>
#include <wchar.h>

#include "icon32_bmp.h"

/* 与 crates/app/src/addin.rs 的 COM_CLSID / COM_PROG_ID 保持一致：
 * CLSID = {A3E5C0D4-7B61-4E8A-9F42-6D2B1C8E5A90}，ProgId = CameraRenamer.AddIn */
static const GUID CLSID_CameraRenamer = {
    0xA3E5C0D4, 0x7B61, 0x4E8A,
    {0x9F, 0x42, 0x6D, 0x2B, 0x1C, 0x8E, 0x5A, 0x90}
};
static const GUID IID_IUnknown_ = {
    0x00000000, 0x0000, 0x0000,
    {0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}
};
static const GUID IID_IDispatch_ = {
    0x00020400, 0x0000, 0x0000,
    {0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}
};
static const GUID IID_IDTExtensibility2_ = {
    0xB65AD801, 0xABAF, 0x11D0,
    {0xBB, 0x8B, 0x00, 0xA0, 0xC9, 0x0F, 0x27, 0x44}
};
static const GUID IID_IRibbonExtensibility_ = {
    0x000C0396, 0x0000, 0x0000,
    {0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}
};
static const GUID IID_IPictureDisp_ = {
    0x7BF80980, 0xBF32, 0x101A,
    {0x8B, 0xBB, 0x00, 0xAA, 0x00, 0x30, 0x0C, 0xAB}
};
static const GUID IID_IClassFactory_ = {
    0x00000001, 0x0000, 0x0000,
    {0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}
};
static const GUID GUID_Null_ = {0, 0, 0, {0, 0, 0, 0, 0, 0, 0, 0}};

static const char CUSTOM_UI_XML[] =
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"
    "<customUI xmlns=\"http://schemas.microsoft.com/office/2009/07/customui\" loadImage=\"GetImage\">\n"
    "  <ribbon>\n"
    "    <tabs>\n"
    "      <tab id=\"CameraRenamerTab\" label=\"相机照片工具\">\n"
    "        <group id=\"CameraRenamerGroup\" label=\"导入\">\n"
    "          <button id=\"CameraRenamerImport\" label=\"导入当前演示文稿\" size=\"large\" image=\"icon32\"\n"
    "                  onAction=\"OnImportPresentation\"\n"
    "                  screentip=\"导入到相机\"\n"
    "                  supertip=\"把当前演示文稿逐页转成 JPG，接续相机已有编号写入存储卡。原文件不动，卡上同名文件默认跳过。\"/>\n"
    "          <button id=\"CameraRenamerOpen\" label=\"打开工具\" size=\"large\" image=\"icon32\"\n"
    "                  onAction=\"OnOpenTool\"\n"
    "                  screentip=\"打开相机照片工具\"\n"
    "                  supertip=\"打开主程序窗口，查看相机状态或选择其他 PPT。\"/>\n"
    "        </group>\n"
    "      </tab>\n"
    "    </tabs>\n"
    "  </ribbon>\n"
    "</customUI>\n";

/* ------------------------------------------------------------------ */
/* 对象与接口                                                          */
/* ------------------------------------------------------------------ */

/* IDTExtensibility2 在 Office 类型库里是 dual 接口：Office 可能直接按 vtable
 * 调用（IUnknown 3 + IDispatch 4 + 5 个方法），所以 vtable 必须补齐槽位，
 * 否则只给 IDispatch 的 7 个槽会被越界调用。 */
typedef struct ExtVtbl {
    /* IUnknown */
    HRESULT (STDMETHODCALLTYPE *QueryInterface)(IDispatch *, REFIID, void **);
    ULONG (STDMETHODCALLTYPE *AddRef)(IDispatch *);
    ULONG (STDMETHODCALLTYPE *Release)(IDispatch *);
    /* IDispatch */
    HRESULT (STDMETHODCALLTYPE *GetTypeInfoCount)(IDispatch *, UINT *);
    HRESULT (STDMETHODCALLTYPE *GetTypeInfo)(IDispatch *, UINT, LCID, ITypeInfo **);
    HRESULT (STDMETHODCALLTYPE *GetIDsOfNames)(IDispatch *, REFIID, LPOLESTR *, UINT, LCID, DISPID *);
    HRESULT (STDMETHODCALLTYPE *Invoke)(IDispatch *, DISPID, REFIID, LCID, WORD, DISPPARAMS *,
                                       VARIANT *, EXCEPINFO *, UINT *);
    /* IDTExtensibility2 方法槽（vtable 直调时用） */
    HRESULT (STDMETHODCALLTYPE *OnConnection)(IDispatch *, IDispatch *, LONG, IDispatch *, SAFEARRAY **);
    HRESULT (STDMETHODCALLTYPE *OnDisconnection)(IDispatch *, LONG, SAFEARRAY **);
    HRESULT (STDMETHODCALLTYPE *OnAddInsUpdate)(IDispatch *, SAFEARRAY **);
    HRESULT (STDMETHODCALLTYPE *OnStartup)(IDispatch *, SAFEARRAY **);
    HRESULT (STDMETHODCALLTYPE *OnBeginShutdown)(IDispatch *, SAFEARRAY **);
} ExtVtbl;

typedef struct RibVtbl {
    /* IUnknown */
    HRESULT (STDMETHODCALLTYPE *QueryInterface)(IDispatch *, REFIID, void **);
    ULONG (STDMETHODCALLTYPE *AddRef)(IDispatch *);
    ULONG (STDMETHODCALLTYPE *Release)(IDispatch *);
    /* IDispatch */
    HRESULT (STDMETHODCALLTYPE *GetTypeInfoCount)(IDispatch *, UINT *);
    HRESULT (STDMETHODCALLTYPE *GetTypeInfo)(IDispatch *, UINT, LCID, ITypeInfo **);
    HRESULT (STDMETHODCALLTYPE *GetIDsOfNames)(IDispatch *, REFIID, LPOLESTR *, UINT, LCID, DISPID *);
    HRESULT (STDMETHODCALLTYPE *Invoke)(IDispatch *, DISPID, REFIID, LCID, WORD, DISPPARAMS *,
                                       VARIANT *, EXCEPINFO *, UINT *);
    /* IRibbonExtensibility::GetCustomUI（dual 直调时的槽位） */
    HRESULT (STDMETHODCALLTYPE *GetCustomUI)(IDispatch *, BSTR, BSTR *);
} RibVtbl;

typedef struct ConnectObj {
    IDispatch ext; /* IDTExtensibility2：DispId 1..5 */
    IDispatch rib; /* IRibbonExtensibility：DispId 1；回调 2..4 */
    LONG ref;
    IDispatch *app; /* PowerPoint.Application */
} ConnectObj;

static volatile LONG g_live = 0; /* 活动对象数 */
static volatile LONG g_locks = 0; /* LockServer 计数 */

static void warn_box(const wchar_t *msg)
{
    MessageBoxW(NULL, msg, L"相机照片工具", MB_OK | MB_ICONWARNING);
}

/* ------------------------------------------------------------------ */
/* 工具函数                                                            */
/* ------------------------------------------------------------------ */

static BSTR utf8_to_bstr(const char *s)
{
    int n = MultiByteToWideChar(CP_UTF8, 0, s, -1, NULL, 0);
    if (n <= 0) return NULL;
    wchar_t *w = (wchar_t *)CoTaskMemAlloc((size_t)n * sizeof(wchar_t));
    if (!w) return NULL;
    MultiByteToWideChar(CP_UTF8, 0, s, -1, w, n);
    BSTR b = SysAllocStringLen(w, (UINT)(n - 1));
    CoTaskMemFree(w);
    return b;
}

static IDispatch *variant_disp(VARIANT *v)
{
    if (!v) return NULL;
    if (v->vt == VT_DISPATCH && v->pdispVal) return v->pdispVal;
    if (v->vt == (VT_DISPATCH | VT_BYREF) && v->ppdispVal && *v->ppdispVal)
        return *v->ppdispVal;
    if (v->vt == VT_UNKNOWN && v->punkVal) {
        IDispatch *d = NULL;
        if (SUCCEEDED(v->punkVal->lpVtbl->QueryInterface(v->punkVal, &IID_IDispatch_, (void **)&d)))
            return d;
    }
    if (v->vt == (VT_UNKNOWN | VT_BYREF) && v->ppunkVal && *v->ppunkVal) {
        IDispatch *d = NULL;
        if (SUCCEEDED((*v->ppunkVal)->lpVtbl->QueryInterface(*v->ppunkVal, &IID_IDispatch_, (void **)&d)))
            return d;
    }
    if (v->vt == (VT_VARIANT | VT_BYREF) && v->pvarVal) return variant_disp(v->pvarVal);
    return NULL;
}

/* ------------------------------------------------------------------ */
/* 找到主程序并启动                                                    */
/* ------------------------------------------------------------------ */

static BOOL file_exists_w(const wchar_t *p)
{
    DWORD a = GetFileAttributesW(p);
    return a != INVALID_FILE_ATTRIBUTES && !(a & FILE_ATTRIBUTE_DIRECTORY);
}

static BOOL find_tool_exe(wchar_t *out, DWORD cch)
{
    HKEY hk = NULL;
    if (RegOpenKeyExW(HKEY_CURRENT_USER, L"Software\\CameraRenamer", 0, KEY_READ, &hk) ==
        ERROR_SUCCESS) {
        wchar_t buf[MAX_PATH];
        DWORD type = 0;
        DWORD size = sizeof(buf);
        if (RegQueryValueExW(hk, L"ExePath", NULL, &type, (BYTE *)buf, &size) == ERROR_SUCCESS &&
            type == REG_SZ) {
            buf[MAX_PATH - 1] = 0;
            if (file_exists_w(buf)) {
                lstrcpynW(out, buf, (int)cch);
                RegCloseKey(hk);
                return TRUE;
            }
        }
        RegCloseKey(hk);
    }

    /* 兜底：%LOCALAPPDATA%\camera-renamer\addin\exe-path.txt */
    {
        wchar_t local[MAX_PATH];
        if (GetEnvironmentVariableW(L"LOCALAPPDATA", local, MAX_PATH) > 0) {
            wchar_t path[MAX_PATH];
            wsprintfW(path, L"%s\\camera-renamer\\addin\\exe-path.txt", local);
            HANDLE h = CreateFileW(path, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE,
                                   NULL, OPEN_EXISTING, 0, NULL);
            if (h != INVALID_HANDLE_VALUE) {
                char buf[1024];
                DWORD n = 0;
                if (ReadFile(h, buf, sizeof(buf) - 1, &n, NULL) && n > 0) {
                    buf[n] = 0;
                    while (n > 0 && (buf[n - 1] == '\r' || buf[n - 1] == '\n' ||
                                     buf[n - 1] == ' ' || buf[n - 1] == '\t'))
                        buf[--n] = 0;
                    wchar_t wide[MAX_PATH];
                    if (MultiByteToWideChar(CP_UTF8, 0, buf, -1, wide, MAX_PATH) > 0 &&
                        file_exists_w(wide)) {
                        lstrcpynW(out, wide, (int)cch);
                        CloseHandle(h);
                        return TRUE;
                    }
                }
                CloseHandle(h);
            }
        }
    }
    return FALSE;
}

static void launch_exe(const wchar_t *exe, const wchar_t *args)
{
    wchar_t dir[MAX_PATH];
    lstrcpynW(dir, exe, MAX_PATH);
    wchar_t *slash = wcsrchr(dir, L'\\');
    if (slash) *slash = 0;
    HINSTANCE r = ShellExecuteW(NULL, L"open", exe, args, dir, SW_SHOWNORMAL);
    if ((INT_PTR)r <= 32) {
        wchar_t msg[MAX_PATH * 2];
        wsprintfW(msg, L"无法启动相机照片工具：\n%s", exe);
        warn_box(msg);
    }
}

/* ------------------------------------------------------------------ */
/* PowerPoint 自动化（晚绑定，不依赖 PIA）                             */
/* ------------------------------------------------------------------ */

static HRESULT disp_id(IDispatch *obj, const wchar_t *name, DISPID *id)
{
    LPOLESTR n = (LPOLESTR)name;
    return obj->lpVtbl->GetIDsOfNames(obj, &GUID_Null_, &n, 1, LOCALE_USER_DEFAULT, id);
}

static HRESULT disp_invoke(IDispatch *obj, DISPID id, WORD flags, VARIANT *args,
                           int nargs, VARIANT *res)
{
    DISPPARAMS dp;
    dp.rgvarg = args;
    dp.rgdispidNamedArgs = NULL;
    dp.cArgs = (UINT)nargs;
    dp.cNamedArgs = 0;
    return obj->lpVtbl->Invoke(obj, id, &GUID_Null_, LOCALE_USER_DEFAULT, flags, &dp, res,
                               NULL, NULL);
}

static BOOL disp_get_prop(IDispatch *obj, const wchar_t *name, VARIANT *out)
{
    DISPID id;
    VariantInit(out);
    if (!obj) return FALSE;
    if (FAILED(disp_id(obj, name, &id))) return FALSE;
    if (FAILED(disp_invoke(obj, id, DISPATCH_PROPERTYGET | DISPATCH_METHOD, NULL, 0, out))) {
        VariantClear(out);
        VariantInit(out);
        return FALSE;
    }
    return TRUE;
}

/* 把当前演示文稿另存为临时副本（含未保存修改）；失败时退回原文件路径。 */
static BOOL build_temp_copy(ConnectObj *o, wchar_t *out, size_t out_cch)
{
    IDispatch *app = o->app;
    if (!app) return FALSE;

    VARIANT vpres;
    if (!disp_get_prop(app, L"ActivePresentation", &vpres)) return FALSE;
    IDispatch *pres = (vpres.vt == VT_DISPATCH) ? vpres.pdispVal : NULL;
    if (!pres) {
        VariantClear(&vpres);
        return FALSE;
    }

    wchar_t full[MAX_PATH];
    full[0] = 0;
    VARIANT vfull;
    if (disp_get_prop(pres, L"FullName", &vfull)) {
        if (vfull.vt == VT_BSTR && vfull.bstrVal) lstrcpynW(full, vfull.bstrVal, MAX_PATH);
        VariantClear(&vfull);
    }

    BOOL ok = FALSE;
    wchar_t tempdir[512];
    wchar_t tmp[1024];
    if (GetTempPathW(512, tempdir) > 0) {
        wsprintfW(tmp, L"%scamera-renamer-%u.pptx", tempdir,
                  (unsigned int)GetCurrentProcessId());
        DISPID id;
        if (SUCCEEDED(disp_id(pres, L"SaveCopyAs", &id))) {
            VARIANT args[2];
            VARIANT r;
            VariantInit(&args[0]);
            VariantInit(&args[1]);
            args[0].vt = VT_I4;
            args[0].lVal = 24; /* PpSaveAsFileType.ppSaveAsOpenXMLPresentation */
            args[1].vt = VT_BSTR;
            args[1].bstrVal = SysAllocString(tmp);
            VariantInit(&r);
            if (args[1].bstrVal &&
                SUCCEEDED(disp_invoke(pres, id, DISPATCH_METHOD, args, 2, &r))) {
                WIN32_FILE_ATTRIBUTE_DATA fad;
                if (GetFileAttributesExW(tmp, GetFileExInfoStandard, &fad) && fad.nFileSizeLow > 0) {
                    lstrcpynW(out, tmp, (int)out_cch);
                    ok = TRUE;
                }
            }
            if (args[1].bstrVal) SysFreeString(args[1].bstrVal);
            VariantClear(&r);
            if (!ok) DeleteFileW(tmp);
        }
    }

    if (!ok && full[0] && file_exists_w(full)) {
        lstrcpynW(out, full, (int)out_cch);
        ok = TRUE;
    }
    VariantClear(&vpres);
    return ok;
}

static void do_import(ConnectObj *o)
{
    wchar_t src[MAX_PATH];
    if (!build_temp_copy(o, src, MAX_PATH)) {
        warn_box(L"没有打开的演示文稿，或无法读取当前文稿。");
        return;
    }
    wchar_t exe[MAX_PATH];
    if (!find_tool_exe(exe, MAX_PATH)) {
        warn_box(L"找不到 camera-renamer.exe。\n\n请先打开一次「相机照片工具」，或在程序里「设置 → PowerPoint 插件」重新安装插件。");
        return;
    }
    wchar_t args[MAX_PATH + 8];
    wsprintfW(args, L"\"%s\"", src);
    launch_exe(exe, args);
}

static void do_open_tool(void)
{
    wchar_t exe[MAX_PATH];
    if (!find_tool_exe(exe, MAX_PATH)) {
        warn_box(L"找不到 camera-renamer.exe。\n\n请先打开一次「相机照片工具」，或在程序里「设置 → PowerPoint 插件」重新安装插件。");
        return;
    }
    launch_exe(exe, L"");
}

/* 功能区按钮图标：BMP → IPictureDisp */
static IDispatch *make_picture(void)
{
    HGLOBAL hmem = GlobalAlloc(GMEM_MOVEABLE, sizeof(ICON32_BMP));
    if (!hmem) return NULL;
    void *p = GlobalLock(hmem);
    if (!p) {
        GlobalFree(hmem);
        return NULL;
    }
    memcpy(p, ICON32_BMP, sizeof(ICON32_BMP));
    GlobalUnlock(hmem);

    IStream *stm = NULL;
    if (FAILED(CreateStreamOnHGlobal(hmem, TRUE, &stm))) {
        GlobalFree(hmem);
        return NULL;
    }
    IDispatch *disp = NULL;
    IPictureDisp *pd = NULL;
    HRESULT hr = OleLoadPicture(stm, (LONG)sizeof(ICON32_BMP), FALSE, &IID_IPictureDisp_,
                                (void **)&pd);
    stm->lpVtbl->Release(stm);
    if (SUCCEEDED(hr) && pd) {
        disp = (IDispatch *)pd; /* IPictureDisp 派生自 IDispatch */
    }
    return disp;
}

/* ------------------------------------------------------------------ */
/* IDispatch 实现                                                      */
/* ------------------------------------------------------------------ */

static ULONG obj_release(ConnectObj *o)
{
    LONG r = InterlockedDecrement(&o->ref);
    if (r == 0) {
        if (o->app) {
            o->app->lpVtbl->Release(o->app);
            o->app = NULL;
        }
        InterlockedDecrement(&g_live);
        HeapFree(GetProcessHeap(), 0, o);
    }
    return (ULONG)r;
}

static HRESULT obj_query(IDispatch *self, ConnectObj *o, REFIID riid, void **ppv)
{
    if (!ppv) return E_POINTER;
    *ppv = NULL;
    if (memcmp(riid, &IID_IUnknown_, sizeof(GUID)) == 0 ||
        memcmp(riid, &IID_IDispatch_, sizeof(GUID)) == 0) {
        *ppv = self;
        InterlockedIncrement(&o->ref);
        return S_OK;
    }
    if (memcmp(riid, &IID_IDTExtensibility2_, sizeof(GUID)) == 0) {
        *ppv = &o->ext;
        InterlockedIncrement(&o->ref);
        return S_OK;
    }
    if (memcmp(riid, &IID_IRibbonExtensibility_, sizeof(GUID)) == 0) {
        *ppv = &o->rib;
        InterlockedIncrement(&o->ref);
        return S_OK;
    }
    return E_NOINTERFACE;
}

static ConnectObj *obj_of_ext(IDispatch *self)
{
    return (ConnectObj *)self;
}

static ConnectObj *obj_of_rib(IDispatch *self)
{
    return (ConnectObj *)((char *)self - offsetof(ConnectObj, rib));
}

/* 名称表：ext 用 1..5 + 101..104；rib 用 1..4 */
static const wchar_t *ext_names[] = {
    L"OnConnection", L"OnDisconnection", L"OnAddInsUpdate", L"OnStartup", L"OnBeginShutdown",
    L"GetCustomUI", L"GetImage", L"OnImportPresentation", L"OnOpenTool"
};
static const DISPID ext_ids[] = {1, 2, 3, 4, 5, 101, 102, 103, 104};

static const wchar_t *rib_names[] = {
    L"GetCustomUI", L"GetImage", L"OnImportPresentation", L"OnOpenTool"
};
static const DISPID rib_ids[] = {1, 2, 3, 4};

static HRESULT map_names(const wchar_t **names, const DISPID *ids, int count,
                         LPOLESTR *rgszNames, UINT cNames, DISPID *rgDispId)
{
    UINT i;
    if (cNames == 0) return E_INVALIDARG;
    for (i = 0; i < cNames; i++) {
        int found = 0;
        int k;
        for (k = 0; k < count; k++) {
            if (lstrcmpiW(rgszNames[i], names[k]) == 0) {
                rgDispId[i] = ids[k];
                found = 1;
                break;
            }
        }
        if (!found) {
            rgDispId[i] = DISPID_UNKNOWN;
            return DISP_E_UNKNOWNNAME;
        }
    }
    return S_OK;
}

static HRESULT dispatch_ribbon(DISPID id, VARIANT *res)
{
    switch (id) {
    case 1: { /* GetCustomUI */
        if (!res) return S_OK;
        VariantInit(res);
        BSTR b = utf8_to_bstr(CUSTOM_UI_XML);
        if (!b) return E_OUTOFMEMORY;
        res->vt = VT_BSTR;
        res->bstrVal = b;
        return S_OK;
    }
    case 2: { /* GetImage */
        if (!res) return S_OK;
        VariantInit(res);
        IDispatch *pic = make_picture();
        if (pic) {
            res->vt = VT_DISPATCH;
            res->pdispVal = pic;
        }
        return S_OK;
    }
    case 3: /* OnImportPresentation */
        /* 注意：do_import 需要对象指针，此处由调用方特殊处理 */
        return E_NOTIMPL;
    case 4: /* OnOpenTool */
        do_open_tool();
        return S_OK;
    default:
        return DISP_E_MEMBERNOTFOUND;
    }
}

/* --- ext（IDTExtensibility2） --- */

static HRESULT STDMETHODCALLTYPE ext_qi(IDispatch *self, REFIID riid, void **ppv)
{
    return obj_query(self, obj_of_ext(self), riid, ppv);
}

static ULONG STDMETHODCALLTYPE ext_addref(IDispatch *self)
{
    return (ULONG)InterlockedIncrement(&obj_of_ext(self)->ref);
}

static ULONG STDMETHODCALLTYPE ext_release(IDispatch *self)
{
    return obj_release(obj_of_ext(self));
}

static HRESULT STDMETHODCALLTYPE ext_get_type_info_count(IDispatch *self, UINT *p)
{
    (void)self;
    if (p) *p = 0;
    return S_OK;
}

static HRESULT STDMETHODCALLTYPE ext_get_type_info(IDispatch *self, UINT i, LCID l, ITypeInfo **pp)
{
    (void)self;
    (void)i;
    (void)l;
    if (pp) *pp = NULL;
    return E_NOTIMPL;
}

static HRESULT STDMETHODCALLTYPE ext_get_ids_of_names(IDispatch *self, REFIID riid,
                                                      LPOLESTR *rgszNames, UINT cNames,
                                                      LCID lcid, DISPID *rgDispId)
{
    (void)self;
    (void)riid;
    (void)lcid;
    if (!rgszNames || !rgDispId) return E_INVALIDARG;
    return map_names(ext_names, ext_ids, 9, rgszNames, cNames, rgDispId);
}

static HRESULT STDMETHODCALLTYPE ext_invoke(IDispatch *self, DISPID id, REFIID riid, LCID lcid,
                                            WORD flags, DISPPARAMS *dp, VARIANT *res,
                                            EXCEPINFO *ei, UINT *argerr)
{
    (void)riid;
    (void)lcid;
    (void)flags;
    (void)ei;
    (void)argerr;
    ConnectObj *o = obj_of_ext(self);

    if (res) VariantInit(res);

    if (id == 1 || id == 101) {
        /* ext 上 Dispid 1 = OnConnection；若只有一个 BSTR 参数则是 GetCustomUI（兜底） */
        if (id == 101 || (dp && dp->cArgs == 1 && dp->rgvarg[0].vt == VT_BSTR)) {
            if (!res) return S_OK;
            BSTR b = utf8_to_bstr(CUSTOM_UI_XML);
            if (!b) return E_OUTOFMEMORY;
            res->vt = VT_BSTR;
            res->bstrVal = b;
            return S_OK;
        }
        if (dp && dp->cArgs >= 1) {
            VARIANT *appv = &dp->rgvarg[dp->cArgs - 1]; /* 第一个逻辑参数在最后 */
            IDispatch *app = variant_disp(appv);
            if (app) {
                app->lpVtbl->AddRef(app);
                if (o->app) o->app->lpVtbl->Release(o->app);
                o->app = app;
            }
        }
        return S_OK;
    }
    if (id == 2) { /* OnDisconnection */
        if (o->app) {
            o->app->lpVtbl->Release(o->app);
            o->app = NULL;
        }
        return S_OK;
    }
    if (id == 3 || id == 4 || id == 5) return S_OK;
    if (id == 102 || id == 103 || id == 104) {
        if (id == 103) {
            do_import(o);
            return S_OK;
        }
        if (id == 102) {
            if (!res) return S_OK;
            IDispatch *pic = make_picture();
            if (pic) {
                res->vt = VT_DISPATCH;
                res->pdispVal = pic;
            }
            return S_OK;
        }
        if (id == 104) {
            do_open_tool();
            return S_OK;
        }
    }
    return DISP_E_MEMBERNOTFOUND;
}

/* --- rib（IRibbonExtensibility + 回调） --- */

static HRESULT STDMETHODCALLTYPE rib_qi(IDispatch *self, REFIID riid, void **ppv)
{
    return obj_query(self, obj_of_rib(self), riid, ppv);
}

static ULONG STDMETHODCALLTYPE rib_addref(IDispatch *self)
{
    return (ULONG)InterlockedIncrement(&obj_of_rib(self)->ref);
}

static ULONG STDMETHODCALLTYPE rib_release(IDispatch *self)
{
    return obj_release(obj_of_rib(self));
}

static HRESULT STDMETHODCALLTYPE rib_get_type_info_count(IDispatch *self, UINT *p)
{
    (void)self;
    if (p) *p = 0;
    return S_OK;
}

static HRESULT STDMETHODCALLTYPE rib_get_type_info(IDispatch *self, UINT i, LCID l, ITypeInfo **pp)
{
    (void)self;
    (void)i;
    (void)l;
    if (pp) *pp = NULL;
    return E_NOTIMPL;
}

static HRESULT STDMETHODCALLTYPE rib_get_ids_of_names(IDispatch *self, REFIID riid,
                                                      LPOLESTR *rgszNames, UINT cNames,
                                                      LCID lcid, DISPID *rgDispId)
{
    (void)self;
    (void)riid;
    (void)lcid;
    if (!rgszNames || !rgDispId) return E_INVALIDARG;
    return map_names(rib_names, rib_ids, 4, rgszNames, cNames, rgDispId);
}

static HRESULT STDMETHODCALLTYPE rib_invoke(IDispatch *self, DISPID id, REFIID riid, LCID lcid,
                                            WORD flags, DISPPARAMS *dp, VARIANT *res,
                                            EXCEPINFO *ei, UINT *argerr)
{
    (void)riid;
    (void)lcid;
    (void)flags;
    (void)dp;
    (void)ei;
    (void)argerr;
    ConnectObj *o = obj_of_rib(self);
    if (res) VariantInit(res);

    if (id == 3) { /* OnImportPresentation */
        do_import(o);
        return S_OK;
    }
    return dispatch_ribbon(id, res);
}

/* --- 直接 vtable 调用时的 5 个槽位实现 --- */

static HRESULT STDMETHODCALLTYPE ext_vt_on_connection(IDispatch *self, IDispatch *Application,
                                                      LONG ConnectMode, IDispatch *AddInInst,
                                                      SAFEARRAY **custom)
{
    (void)ConnectMode;
    (void)AddInInst;
    (void)custom;
    ConnectObj *o = obj_of_ext(self);
    if (Application) {
        Application->lpVtbl->AddRef(Application);
        if (o->app) o->app->lpVtbl->Release(o->app);
        o->app = Application;
    }
    return S_OK;
}

static HRESULT STDMETHODCALLTYPE ext_vt_on_disconnection(IDispatch *self, LONG RemoveMode,
                                                         SAFEARRAY **custom)
{
    (void)RemoveMode;
    (void)custom;
    ConnectObj *o = obj_of_ext(self);
    if (o->app) {
        o->app->lpVtbl->Release(o->app);
        o->app = NULL;
    }
    return S_OK;
}

static HRESULT STDMETHODCALLTYPE ext_vt_on_addins_update(IDispatch *self, SAFEARRAY **custom)
{
    (void)self;
    (void)custom;
    return S_OK;
}

static HRESULT STDMETHODCALLTYPE ext_vt_on_startup(IDispatch *self, SAFEARRAY **custom)
{
    (void)self;
    (void)custom;
    return S_OK;
}

static HRESULT STDMETHODCALLTYPE ext_vt_on_begin_shutdown(IDispatch *self, SAFEARRAY **custom)
{
    (void)self;
    (void)custom;
    return S_OK;
}

static HRESULT STDMETHODCALLTYPE rib_vt_get_custom_ui(IDispatch *self, BSTR ribbon_id,
                                                      BSTR *ribbon_xml)
{
    (void)self;
    (void)ribbon_id;
    if (ribbon_xml) *ribbon_xml = NULL;
    BSTR b = utf8_to_bstr(CUSTOM_UI_XML);
    if (!b) return E_OUTOFMEMORY;
    if (ribbon_xml) {
        *ribbon_xml = b;
    } else {
        SysFreeString(b);
    }
    return S_OK;
}

static ExtVtbl ext_vtbl = {
    ext_qi, ext_addref, ext_release, ext_get_type_info_count, ext_get_type_info,
    ext_get_ids_of_names, ext_invoke,
    ext_vt_on_connection, ext_vt_on_disconnection, ext_vt_on_addins_update,
    ext_vt_on_startup, ext_vt_on_begin_shutdown
};
static RibVtbl rib_vtbl = {
    rib_qi, rib_addref, rib_release, rib_get_type_info_count, rib_get_type_info,
    rib_get_ids_of_names, rib_invoke,
    rib_vt_get_custom_ui
};

/* ------------------------------------------------------------------ */
/* IClassFactory                                                       */
/* ------------------------------------------------------------------ */

typedef struct Factory {
    IClassFactory cf;
    LONG ref;
} Factory;

static HRESULT STDMETHODCALLTYPE fac_qi(IClassFactory *self, REFIID riid, void **ppv)
{
    Factory *f = (Factory *)self;
    if (!ppv) return E_POINTER;
    *ppv = NULL;
    if (memcmp(riid, &IID_IUnknown_, sizeof(GUID)) == 0 ||
        memcmp(riid, &IID_IClassFactory_, sizeof(GUID)) == 0) {
        *ppv = self;
        InterlockedIncrement(&f->ref);
        return S_OK;
    }
    return E_NOINTERFACE;
}

static ULONG STDMETHODCALLTYPE fac_addref(IClassFactory *self)
{
    Factory *f = (Factory *)self;
    return (ULONG)InterlockedIncrement(&f->ref);
}

static ULONG STDMETHODCALLTYPE fac_release(IClassFactory *self)
{
    Factory *f = (Factory *)self;
    return (ULONG)InterlockedDecrement(&f->ref); /* 静态单例，归零不释放 */
}

static HRESULT STDMETHODCALLTYPE fac_create(IClassFactory *self, IUnknown *outer, REFIID riid,
                                            void **ppv)
{
    (void)self;
    if (ppv) *ppv = NULL;
    if (outer) return CLASS_E_NOAGGREGATION;
    ConnectObj *o = (ConnectObj *)HeapAlloc(GetProcessHeap(), HEAP_ZERO_MEMORY, sizeof(ConnectObj));
    if (!o) return E_OUTOFMEMORY;
    o->ext.lpVtbl = (IDispatchVtbl *)&ext_vtbl;
    o->rib.lpVtbl = (IDispatchVtbl *)&rib_vtbl;
    o->ref = 1;
    InterlockedIncrement(&g_live);

    HRESULT hr = obj_query(&o->ext, o, riid, ppv);
    /* 丢掉创建时的初始引用：成功时由 QI 的引用交给调用方，失败时对象归零释放 */
    InterlockedDecrement(&o->ref);
    if (FAILED(hr) || o->ref == 0) {
        if (o->ref == 0) {
            if (o->app) o->app->lpVtbl->Release(o->app);
            InterlockedDecrement(&g_live);
            HeapFree(GetProcessHeap(), 0, o);
        }
    }
    return hr;
}

static HRESULT STDMETHODCALLTYPE fac_lock(IClassFactory *self, BOOL lock)
{
    (void)self;
    if (lock)
        InterlockedIncrement(&g_locks);
    else
        InterlockedDecrement(&g_locks);
    return S_OK;
}

static IClassFactoryVtbl fac_vtbl = {fac_qi, fac_addref, fac_release, fac_create, fac_lock};
static Factory g_factory = {{&fac_vtbl}, 1};

/* ------------------------------------------------------------------ */
/* DLL 导出                                                            */
/* ------------------------------------------------------------------ */

__declspec(dllexport) HRESULT STDMETHODCALLTYPE DllGetClassObject(REFCLSID rclsid, REFIID riid,
                                                                  void **ppv)
{
    if (!ppv) return E_POINTER;
    *ppv = NULL;
    if (memcmp(rclsid, &CLSID_CameraRenamer, sizeof(GUID)) != 0) return CLASS_E_CLASSNOTAVAILABLE;
    if (memcmp(riid, &IID_IUnknown_, sizeof(GUID)) != 0 &&
        memcmp(riid, &IID_IClassFactory_, sizeof(GUID)) != 0)
        return E_NOINTERFACE;
    *ppv = &g_factory;
    InterlockedIncrement(&g_factory.ref);
    return S_OK;
}

__declspec(dllexport) HRESULT STDMETHODCALLTYPE DllCanUnloadNow(void)
{
    return (g_live == 0 && g_locks == 0) ? S_OK : S_FALSE;
}

__declspec(dllexport) HRESULT STDMETHODCALLTYPE DllRegisterServer(void)
{
    return S_OK; /* 由 camera-renamer.exe 写注册表（支持 32/64 位与 HKCU/HKLM） */
}

__declspec(dllexport) HRESULT STDMETHODCALLTYPE DllUnregisterServer(void)
{
    return S_OK;
}

BOOL WINAPI DllMain(HINSTANCE inst, DWORD reason, LPVOID reserved)
{
    (void)inst;
    (void)reserved;
    if (reason == DLL_PROCESS_ATTACH) {
        /* 不需要额外初始化 */
    }
    return TRUE;
}
