//! Excel's PDF engine, confined to a separate child process and one STA thread.
use anyhow::{ensure, Context, Result};
use serde_json::Value;
use std::{fs, path::Path};
use windows::{
    core::{Interface, GUID, PCWSTR, VARIANT},
    Win32::{Foundation::HWND, System::Com::*, UI::WindowsAndMessaging::GetWindowThreadProcessId},
};
struct Dispatch(IDispatch);
fn retry<T>(mut operation: impl FnMut() -> windows::core::Result<T>) -> windows::core::Result<T> {
    let start = std::time::Instant::now();
    loop {
        match operation() {
            Err(error)
                if [0x80010001u32, 0x8001010au32].contains(&(error.code().0 as u32))
                    && start.elapsed() < std::time::Duration::from_secs(15) =>
            {
                std::thread::sleep(std::time::Duration::from_millis(150))
            }
            result => return result,
        }
    }
}
impl Dispatch {
    fn invoke(&self, name: &str, flags: DISPATCH_FLAGS, mut args: Vec<VARIANT>) -> Result<VARIANT> {
        let name: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        let mut id = 0;
        unsafe {
            retry(|| {
                self.0
                    .GetIDsOfNames(&GUID::zeroed(), &PCWSTR(name.as_ptr()), 1, 0x409, &mut id)
            })?;
            args.reverse();
            let mut named = -3i32;
            let params = DISPPARAMS {
                rgvarg: args.as_mut_ptr(),
                rgdispidNamedArgs: if flags == DISPATCH_PROPERTYPUT {
                    &mut named
                } else {
                    std::ptr::null_mut()
                },
                cArgs: args.len() as u32,
                cNamedArgs: u32::from(flags == DISPATCH_PROPERTYPUT),
            };
            let mut result = VARIANT::new();
            let mut error = EXCEPINFO::default();
            retry(|| {
                self.0.Invoke(
                    id,
                    &GUID::zeroed(),
                    0x409,
                    flags,
                    &params,
                    Some(&mut result),
                    Some(&mut error),
                    None,
                )
            })
            .map_err(|e| {
                anyhow::anyhow!(
                    "Excel {}: {} {}",
                    String::from_utf16_lossy(&name[..name.len() - 1]),
                    e,
                    error.bstrDescription.to_string()
                )
            })?;
            Ok(result)
        }
    }
    fn get(&self, name: &str) -> Result<VARIANT> {
        self.invoke(name, DISPATCH_PROPERTYGET, vec![])
    }
    fn set(&self, name: &str, value: impl Into<VARIANT>) -> Result<()> {
        self.invoke(name, DISPATCH_PROPERTYPUT, vec![value.into()])?;
        Ok(())
    }
    fn method(&self, name: &str, args: Vec<VARIANT>) -> Result<VARIANT> {
        self.invoke(name, DISPATCH_METHOD, args)
    }
    fn object(value: VARIANT) -> Result<Self> {
        unsafe {
            let raw = &value.as_raw().Anonymous.Anonymous;
            ensure!(raw.vt == 9, "Excel không trả về đối tượng");
            let ptr = raw.Anonymous.pdispVal;
            let obj = IDispatch::from_raw_borrowed(&ptr)
                .context("Đối tượng Excel rỗng")?
                .clone();
            Ok(Self(obj))
        }
    }
    fn child(&self, name: &str) -> Result<Self> {
        Self::object(self.get(name)?)
    }
}
struct Excel(Dispatch);
impl Drop for Excel {
    fn drop(&mut self) {
        let _ = self.0.method("Quit", vec![]);
    }
}
pub fn worker(plan: &Path) -> Result<()> {
    let dir = plan.parent().context("Thiếu thư mục xuất")?;
    let value: Value = serde_json::from_slice(&fs::read(plan)?)?;
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    let result = run(&value, dir);
    unsafe {
        CoUninitialize();
    }
    fs::write(
        dir.join("result.json"),
        serde_json::to_vec(&match &result {
            Ok(()) => serde_json::json!({"ok":true}),
            Err(e) => serde_json::json!({"ok":false,"error":format!("{e:#}")}),
        })?,
    )?;
    result
}
fn run(v: &Value, dir: &Path) -> Result<()> {
    ensure!(!dir.join("cancel").exists(),"Đã hủy xuất Excel");
    // Excel.Application's stable COM class identifier. CoCreateInstance creates our own instance.
    let cls = GUID::from_u128(0x00024500_0000_0000_c000_000000000046);
    let excel = Excel(Dispatch(
        unsafe { CoCreateInstance(&cls, None, CLSCTX_LOCAL_SERVER) }
            .context("Cần Microsoft Excel trên máy để xuất PDF đúng bố cục")?,
    ));
    let hwnd = i32::try_from(&excel.0.get("Hwnd")?)?;
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(HWND(hwnd as isize as *mut _), Some(&mut pid));
    }
    ensure!(pid != 0, "Không xác định được tiến trình Excel");
    fs::write(dir.join("excel.pid"), pid.to_string())?;
    ensure!(!dir.join("cancel").exists(),"Đã hủy xuất Excel");
    excel.0.set("Visible", false)?;
    excel.0.set("DisplayAlerts", false)?;
    excel.0.set("EnableEvents", false)?;
    excel.0.set("AskToUpdateLinks", false)?;
    excel.0.set("AutomationSecurity", 3i32)?;
    // A blank workbook lets us set manual calculation before opening the cached source.
    let books = excel.0.child("Workbooks")?;
    let blank = Dispatch::object(books.method("Add", vec![])?)?;
    excel.0.set("Calculation", -4135i32)?;
    excel.0.set("CalculateBeforeSave", false)?;

    let export_one = |item_dir: &Path, sheet_name: &str, print_area: &str| -> Result<()> {
        let workbook = Dispatch::object(books.method(
            "Open",
            vec![
                VARIANT::from(item_dir.join("source.xlsx").to_string_lossy().as_ref()),
                0i32.into(),
                true.into(),
            ],
        )?)?;
        let res = (|| -> Result<()> {
            let sheets = workbook.child("Worksheets")?;
            let sheet = Dispatch::object(sheets.invoke(
                "Item",
                DISPATCH_PROPERTYGET,
                vec![sheet_name.into()],
            )?)?;
            let setup = sheet.child("PageSetup")?;
            setup.set("PrintArea", print_area)?;
            sheet.method(
                "ExportAsFixedFormat",
                vec![
                    0i32.into(),
                    VARIANT::from(item_dir.join("preview.pdf").to_string_lossy().as_ref()),
                    0i32.into(),
                    true.into(),
                    false.into(),
                ],
            )?;
            Ok(())
        })();
        let _ = workbook.method("Close", vec![false.into()]);
        res
    };

    if let Some(items) = v.get("items").and_then(Value::as_array) {
        let mut any_ok = false;
        let mut last_err = None;
        for item in items {
            if dir.join("cancel").exists() {
                last_err = Some(anyhow::anyhow!("Đã hủy xuất Excel"));
                break;
            }
            let item_dir_str = item["dir"].as_str().unwrap_or("");
            let sheet_name = item["sheet"].as_str().unwrap_or("");
            let print_area = item["range"].as_str().unwrap_or("");
            if item_dir_str.is_empty() || sheet_name.is_empty() || print_area.is_empty() {
                continue;
            }
            let item_dir = Path::new(item_dir_str);
            let res = export_one(item_dir, sheet_name, print_area);
            let status_json = match &res {
                Ok(()) => {
                    any_ok = true;
                    serde_json::json!({"ok":true})
                }
                Err(e) => {
                    let msg = format!("{e:#}");
                    last_err = Some(anyhow::anyhow!("{}", msg));
                    serde_json::json!({"ok":false,"error":msg})
                }
            };
            let _ = fs::write(
                item_dir.join("result.json"),
                serde_json::to_vec(&status_json).unwrap_or_default(),
            );
        }
        let _ = blank.method("Close", vec![false.into()]);
        if !any_ok {
            if let Some(e) = last_err {
                return Err(e);
            }
        }
        return Ok(());
    }

    let sheet_name = v["sheet"].as_str().context("Thiếu sheet")?;
    let print_area = v["range"].as_str().context("Thiếu vùng in")?;
    let result = export_one(dir, sheet_name, print_area);
    let _ = blank.method("Close", vec![false.into()]);
    result
}
