//! Tab C1 → XMP: áp ô tick và ô bù trừ lên file ngay trên máy, theo logic của peaSuite (lõi đọc/sửa file ở `preset`).
//!
//! Ba chế độ:
//!
//! - `C1ToLr`: với mỗi thông số được tick, lấy giá trị đang áp dụng trong `.cos` (ưu tiên `AL` hơn `DL`), CỘNG bù trừ,
//!   kẹp về khoảng của Lightroom rồi ghi vào bản sao của XMP mẫu. Thông số `.cos` không có thì bỏ qua (không lỗi); thuộc
//!   tính XMP mẫu không có thì báo lỗi cho file đó, trừ `Brightness` (thanh trượt đã bị bỏ từ Process Version 2012).
//!   `Rotation` chép góc xoay sang `tiff:Orientation`. White Balance vector → Temperature/Tint KHÔNG tính ở đây: bảng quy
//!   đổi của peaSuite chỉ hiệu chỉnh trên một máy ảnh và chưa được kiểm chứng với dữ liệu Lightroom thật, nên giá trị do
//!   server tính (đã gồm cả bù trừ Temp/Tint) được truyền vào `convert` và ghi nguyên.
//! - `C1ToC1`: cộng bù trừ vào style `.costyle`; thông số style chưa đặt thì thêm mới (xem `preset::update_costyle`).
//!   White Balance chỉ cộng vào Kelvin/Tint style đã lưu (xem `preset::shift_costyle_white_balance`).
//! - `LrToLr`: cộng bù trừ vào giá trị đang có của `.xmp`; White Balance cộng thẳng vào Temperature/Tint rồi kẹp. Ô
//!   Brightness luôn bị bỏ qua (XMP hiện đại không có thuộc tính này).
//!
//! Hai chế độ sửa tại chỗ coi thông số thiếu là 0 (giá trị trung tính của cả hai định dạng); riêng White Balance thiếu thì
//! bỏ qua, vì không có "0 Kelvin" nào có nghĩa. Mọi con số đều được `preset` kẹp về khoảng hợp lệ lúc ghi.

use super::{
    convert::{BatchItem, C1Checks, C1Mode, C1Offsets, ItemOutcome, ItemResult, Writer, is_plain_file_name},
    preset::{self, Params, PresetError, WhiteBalance},
};

/// Những gì cần biết để xử lý một file: chế độ, ô tick, ô bù trừ và (C1 → LR) XMP mẫu.
#[derive(Clone, Copy, Debug)]
pub struct Plan<'a> {
    pub mode: C1Mode,
    pub checks: C1Checks,
    pub offsets: C1Offsets,
    /// Nội dung XMP mẫu (chỉ chế độ C1 → LR).
    pub template: Option<&'a str>,
}

impl Plan<'_> {
    /// Ô tick thực sự có hiệu lực: ô bị khoá của chế độ luôn tắt dù trạng thái trên giao diện thế nào.
    pub fn effective_checks(&self) -> C1Checks {
        let checks = self.checks;
        C1Checks {
            brightness: checks.brightness && !self.mode.brightness_locked(),
            rotation: checks.rotation && !self.mode.rotation_locked(),
            ..checks
        }
    }

    /// C1 → LR có tick White Balance: Temperature/Tint phải do server tính (xem `process_with_server_wb`). Các trường hợp
    /// còn lại xử lý hết trên máy (`process_local`).
    pub fn needs_server_wb(&self) -> bool {
        self.mode == C1Mode::C1ToLr && self.effective_checks().wb
    }
}

/// Nội dung MỚI của một file nguồn (`source` là `.cos` ở `C1ToLr`, `.costyle` ở `C1ToC1`, `.xmp` ở `LrToLr`).
/// `server_wb` chỉ dùng ở C1 → LR khi tick White Balance: là Temperature/Tint cuối cùng (đã gồm bù trừ) do server tính.
pub fn convert(plan: &Plan<'_>, source: &str, server_wb: Option<WhiteBalance>) -> Result<String, PresetError> {
    let checks = plan.effective_checks();
    let offsets = &plan.offsets;
    match plan.mode {
        C1Mode::C1ToLr => {
            let cos = preset::parse_cos(source)?;
            // Giá trị `.cos` + bù trừ; `.cos` không có thông số đó thì bỏ qua.
            let transfer = |on: bool, value: Option<f64>, offset: f64| on.then(|| value.map(|v| v + offset)).flatten();
            let picked = Params {
                exposure: transfer(checks.exposure, cos.exposure, offsets.exposure),
                saturation: transfer(checks.saturation, cos.saturation, offsets.saturation as f64),
                brightness: transfer(checks.brightness, cos.brightness, offsets.brightness as f64),
                shadows: transfer(checks.shadows, cos.shadows, offsets.shadows as f64),
                white_balance: if checks.wb { server_wb } else { None },
                rotation: if checks.rotation { cos.rotation } else { None },
            };
            preset::update_xmp(plan.template.unwrap_or(""), &picked)
        }
        C1Mode::C1ToC1 => {
            let adjusted = adjust(&checks, offsets, &preset::parse_costyle(source)?);
            let updated = preset::update_costyle(source, &adjusted)?;
            if !checks.wb {
                return Ok(updated);
            }
            preset::shift_costyle_white_balance(&updated, offsets.temp as f64, offsets.tint as f64)
        }
        C1Mode::LrToLr => {
            let adjusted = adjust(&checks, offsets, &preset::parse_xmp(source)?);
            preset::update_xmp(source, &adjusted)
        }
    }
}

/// Cộng bù trừ vào giá trị hiện có (chế độ sửa tại chỗ).
fn adjust(checks: &C1Checks, offsets: &C1Offsets, current: &Params) -> Params {
    let shift = |on: bool, value: Option<f64>, offset: f64| on.then(|| value.unwrap_or(0.0) + offset);
    Params {
        exposure: shift(checks.exposure, current.exposure, offsets.exposure),
        saturation: shift(checks.saturation, current.saturation, offsets.saturation as f64),
        brightness: shift(checks.brightness, current.brightness, offsets.brightness as f64),
        shadows: shift(checks.shadows, current.shadows, offsets.shadows as f64),
        white_balance: if checks.wb {
            current.white_balance.map(|wb| WhiteBalance {
                temperature: wb.temperature + offsets.temp as f64,
                tint: wb.tint + offsets.tint as f64,
            })
        } else {
            None
        },
        rotation: None,
    }
}

/// Xử lý một file hoàn toàn trên máy rồi ghi kết quả (mọi chế độ, trừ C1 → LR có tick White Balance).
pub fn process_local(plan: &Plan<'_>, writer: &mut Writer<'_>, item: &BatchItem) -> ItemOutcome {
    match convert(plan, &item.cos_data, None) {
        Ok(content) => writer.write(&item.filename, &content),
        Err(error) => ItemOutcome::Unprocessable { name: item.filename.clone(), error },
    }
}

/// C1 → LR có tick White Balance: `result` là kết quả của server cho một file. Chỉ lấy Temperature/Tint trong XMP server
/// trả về; mọi thông số khác tính ở máy từ `sources` (các file đã gửi đi).
///
/// Tên file do server báo bị kiểm tra lại: phải là tên thường và là một file đã gửi (nên tên giả như `../x` không bao giờ
/// chạm tới đĩa).
pub fn process_with_server_wb(
    plan: &Plan<'_>,
    writer: &mut Writer<'_>,
    sources: &[BatchItem],
    result: &ItemResult,
) -> ItemOutcome {
    let name = result.filename.clone();
    if !result.ok {
        return ItemOutcome::ServerError { name, message: result.message.clone() };
    }
    if !is_plain_file_name(&name) {
        return ItemOutcome::BadName { name };
    }
    let Some(source) = sources.iter().find(|source| source.filename == name) else {
        return ItemOutcome::BadName { name };
    };
    let Some(content) = result.content.as_deref().filter(|content| !content.is_empty()) else {
        return ItemOutcome::EmptyContent { name };
    };
    let white_balance = match preset::parse_xmp(content) {
        Ok(params) => params.white_balance,
        Err(error) => return ItemOutcome::Unprocessable { name, error },
    };
    let Some(white_balance) = white_balance else {
        return ItemOutcome::NoServerWb { name };
    };
    match convert(plan, &source.cos_data, Some(white_balance)) {
        Ok(content) => writer.write(&name, &content),
        Err(error) => ItemOutcome::Unprocessable { name, error },
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use super::*;
    use crate::tools::convert::Output;

    /// `AL` ghi đè Exposure (−0.3); Saturation/Brightness/ShadowRecovery/Rotation chỉ có ở `DL`.
    const COS: &str = r#"<?xml version="1.0"?>
<IMG>
	<VAR Engine="1300">
		<DL>
			<E K="Brightness" V="0" />
			<E K="Exposure" V="0.2" />
			<E K="Rotation" V="90" />
			<E K="Saturation" V="5" />
			<E K="ShadowRecovery" V="15" />
			<E K="WhiteBalance" V="2;1;1.5" />
		</DL>
		<AL>
			<E K="Exposure" V="-0.3" />
		</AL>
	</VAR>
</IMG>
"#;

    const XMP: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""
    xmlns:tiff="http://ns.adobe.com/tiff/1.0/"
    xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
   tiff:Orientation="1"
   crs:Temperature="5500"
   crs:Tint="+0"
   crs:Exposure2012="+0.50"
   crs:Shadows2012="+10"
   crs:Saturation="-5">
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
"#;

    /// Style Capture One: chỉ có thông số đã đặt (không có `Brightness`, `Saturation`), thụt tab như file thật.
    const COSTYLE: &str = r#"<?xml version="1.0"?>
<SL Engine="1300">
	<E K="Exposure" V="0.5" />
	<E K="Name" V="Event" />
	<E K="ShadowRecovery" V="15" />
	<E K="WhiteBalanceTemperature" V="3821" />
	<E K="WhiteBalanceTint" V="-6" />
</SL>
"#;

    /// Thêm thuộc tính `crs:Brightness` (Process Version 2010) vào XMP mẫu.
    fn xmp_with_brightness(value: &str) -> String {
        XMP.replace("   crs:Tint=", &format!("   crs:Brightness=\"{value}\"\n   crs:Tint="))
    }

    fn offsets(exposure: f64, brightness: i64, temp: i64, tint: i64, shadows: i64, saturation: i64) -> C1Offsets {
        C1Offsets { exposure, brightness, temp, tint, shadows, saturation }
    }

    fn none() -> C1Offsets {
        offsets(0.0, 0, 0, 0, 0, 0)
    }

    fn ticks(exposure: bool, brightness: bool, wb: bool, shadows: bool, saturation: bool, rotation: bool) -> C1Checks {
        C1Checks { exposure, brightness, wb, shadows, saturation, rotation }
    }

    fn all_but_rotation() -> C1Checks {
        C1Checks::default()
    }

    fn plan(mode: C1Mode, checks: C1Checks, offsets: C1Offsets, template: Option<&str>) -> Plan<'_> {
        Plan { mode, checks, offsets, template }
    }

    fn xmp_values(content: &str) -> preset::Params {
        preset::parse_xmp(content).unwrap()
    }

    // ----- C1 → LR ------------------------------------------------------------------------------------------------

    #[test]
    fn c1_to_lr_adds_the_offsets_to_the_cos_values_and_writes_them_into_the_template() {
        let wb = WhiteBalance { temperature: 4800.0, tint: 12.0 };
        let checks = all_but_rotation();
        let p = plan(C1Mode::C1ToLr, checks, offsets(0.3, 3, 100, -2, 5, -8), Some(XMP));
        let out = convert(&p, COS, Some(wb)).unwrap();
        let got = xmp_values(&out);
        assert_eq!(got.exposure, Some(0.0), "AL (-0.3) + 0.3, không phải DL (0.2) + 0.3");
        assert_eq!(got.saturation, Some(-3.0), "5 - 8");
        assert_eq!(got.shadows, Some(20.0), "ShadowRecovery 15 + 5");
        assert_eq!(got.white_balance, Some(wb), "White Balance của server được ghi nguyên, không cộng bù trừ lần nữa");
        assert_eq!(got.rotation, Some(preset::Rotation::None), "Rotation mặc định tắt: Orientation của mẫu giữ nguyên");
        assert_eq!(got.brightness, None, "XMP mẫu không có Brightness nên bỏ qua êm");
        assert!(out.contains(r#"crs:Exposure2012="0.00""#) && out.contains(r#"crs:Tint="+12""#), "{out}");
    }

    #[test]
    fn c1_to_lr_copies_the_rotation_only_when_it_is_ticked() {
        let off = plan(C1Mode::C1ToLr, ticks(false, false, false, false, false, false), none(), Some(XMP));
        assert_eq!(convert(&off, COS, None).unwrap(), XMP, "không tick gì thì mẫu giữ nguyên từng byte");
        let on = plan(C1Mode::C1ToLr, ticks(false, false, false, false, false, true), none(), Some(XMP));
        let out = convert(&on, COS, None).unwrap();
        assert_eq!(xmp_values(&out).rotation, Some(preset::Rotation::Cw90));
        assert!(out.contains(r#"tiff:Orientation="6""#));
    }

    #[test]
    fn c1_to_lr_only_touches_the_ticked_parameters() {
        let p = plan(
            C1Mode::C1ToLr,
            ticks(false, false, false, true, false, false),
            offsets(9.0, 9, 9, 9, 0, 9),
            Some(XMP),
        );
        let out = convert(&p, COS, None).unwrap();
        assert_eq!(out, XMP.replace(r#"crs:Shadows2012="+10""#, r#"crs:Shadows2012="+15""#));
    }

    #[test]
    fn c1_to_lr_clamps_the_sum_to_the_lightroom_range() {
        let cos = COS
            .replace(r#"K="Exposure" V="-0.3""#, r#"K="Exposure" V="3.9""#)
            .replace(r#"K="Saturation" V="5""#, r#"K="Saturation" V="95""#);
        let p = plan(C1Mode::C1ToLr, all_but_rotation(), offsets(3.0, 0, 0, 0, 90, 40), Some(XMP));
        let got = xmp_values(&convert(&p, &cos, Some(WhiteBalance { temperature: 99999.0, tint: -999.0 })).unwrap());
        assert_eq!(got.exposure, Some(5.0), "3.9 + 3.0 vượt +5 EV");
        assert_eq!(got.saturation, Some(100.0));
        assert_eq!(got.shadows, Some(100.0), "15 + 90");
        assert_eq!(got.white_balance, Some(WhiteBalance { temperature: 50000.0, tint: -150.0 }));
    }

    #[test]
    fn c1_to_lr_never_writes_plus_minus_zero_or_float_noise() {
        // -0.3 + 0.3 và 0.1 + 0.2 là hai nguồn sai số dấu phẩy động quen thuộc.
        let cos = COS.replace(r#"K="Exposure" V="-0.3""#, r#"K="Exposure" V="0.1""#);
        let p = plan(
            C1Mode::C1ToLr,
            ticks(true, false, false, false, false, false),
            offsets(0.2, 0, 0, 0, 0, 0),
            Some(XMP),
        );
        let out = convert(&p, &cos, None).unwrap();
        assert!(out.contains(r#"crs:Exposure2012="+0.30""#), "{out}");
        let neg = plan(
            C1Mode::C1ToLr,
            ticks(true, false, false, false, false, false),
            offsets(0.3, 0, 0, 0, 0, 0),
            Some(XMP),
        );
        let out = convert(&neg, COS, None).unwrap();
        assert!(out.contains(r#"crs:Exposure2012="0.00""#) && !out.contains("+-"), "{out}");
    }

    #[test]
    fn c1_to_lr_skips_what_the_cos_does_not_have() {
        let cos_without = "<IMG><VAR><DL><E K=\"Saturation\" V=\"5\"/></DL></VAR></IMG>";
        let template = xmp_with_brightness("+50");
        let p = plan(C1Mode::C1ToLr, all_but_rotation(), none(), Some(&template));
        let out = convert(&p, cos_without, None).unwrap();
        let got = xmp_values(&out);
        assert_eq!(got.saturation, Some(5.0), "thông số có thì chuyển");
        assert_eq!(got.brightness, Some(50.0), "`.cos` không có Brightness: giữ giá trị của mẫu");
        assert_eq!(got.exposure, Some(0.5), "`.cos` không có Exposure: giữ giá trị của mẫu");
        assert_eq!(got.shadows, Some(10.0));
    }

    #[test]
    fn c1_to_lr_brightness_goes_into_templates_that_have_it() {
        let template = xmp_with_brightness("+50");
        let p = plan(
            C1Mode::C1ToLr,
            ticks(false, true, false, false, false, false),
            offsets(0.0, 7, 0, 0, 0, 0),
            Some(&template),
        );
        assert_eq!(xmp_values(&convert(&p, COS, None).unwrap()).brightness, Some(7.0), "0 + 7");
    }

    #[test]
    fn c1_to_lr_reports_what_is_wrong_with_the_template_or_the_cos() {
        let missing_attr = |template: &str, checks: C1Checks| {
            convert(
                &plan(C1Mode::C1ToLr, checks, none(), Some(template)),
                COS,
                Some(WhiteBalance { temperature: 5000.0, tint: 0.0 }),
            )
        };
        let no_saturation = XMP.replace("   crs:Saturation=\"-5\"", "");
        assert_eq!(
            missing_attr(&no_saturation, all_but_rotation()),
            Err(PresetError::MissingAttribute("crs:Saturation".into()))
        );
        let no_orientation = XMP.replace("   tiff:Orientation=\"1\"\n", "");
        assert_eq!(
            missing_attr(&no_orientation, ticks(false, false, false, false, false, true)),
            Err(PresetError::MissingAttribute("tiff:Orientation".into()))
        );
        assert!(
            missing_attr(&no_orientation, all_but_rotation()).is_ok(),
            "không tick Rotation thì không cần thuộc tính này"
        );
        let no_temperature = XMP.replace("   crs:Temperature=\"5500\"\n", "");
        assert_eq!(
            missing_attr(&no_temperature, all_but_rotation()),
            Err(PresetError::MissingAttribute("crs:Temperature".into()))
        );
        assert!(matches!(missing_attr("không phải xml", all_but_rotation()), Err(PresetError::Xml(_))));
        let p = plan(C1Mode::C1ToLr, all_but_rotation(), none(), Some(XMP));
        assert!(matches!(convert(&p, "rác", None), Err(PresetError::Xml(_))));
        assert_eq!(convert(&p, "<IMG/>", None), Err(PresetError::MissingElement("VAR")));
        assert!(matches!(
            convert(&plan(C1Mode::C1ToLr, all_but_rotation(), none(), None), COS, None),
            Err(PresetError::Xml(_))
        ));
    }

    #[test]
    fn c1_to_lr_needs_the_server_only_for_white_balance() {
        let yes = plan(C1Mode::C1ToLr, all_but_rotation(), none(), Some(XMP));
        assert!(yes.needs_server_wb());
        let no_wb = plan(C1Mode::C1ToLr, C1Checks { wb: false, ..all_but_rotation() }, none(), Some(XMP));
        assert!(!no_wb.needs_server_wb());
        for mode in [C1Mode::C1ToC1, C1Mode::LrToLr] {
            assert!(
                !plan(mode, all_but_rotation(), none(), None).needs_server_wb(),
                "{mode:?} không bao giờ hỏi server"
            );
        }
    }

    // ----- C1 → C1 ------------------------------------------------------------------------------------------------

    #[test]
    fn c1_to_c1_adds_the_offsets_to_a_style_and_adds_the_keys_it_does_not_set() {
        let p = plan(C1Mode::C1ToC1, all_but_rotation(), offsets(0.1, 1, 500, 5, -20, 10), None);
        let out = convert(&p, COSTYLE, None).unwrap();
        let got = preset::parse_costyle(&out).unwrap();
        assert_eq!(
            (got.exposure, got.shadows, got.saturation, got.brightness),
            (Some(0.6), Some(-5.0), Some(10.0), Some(1.0))
        );
        assert!(!out.contains("0.6000"), "không có số lẻ thừa: {out}");
        assert_eq!(preset::costyle_white_balance(&out).unwrap(), (Some(4321.0), Some(-1.0)));
    }

    #[test]
    fn c1_to_c1_shifts_white_balance_only_when_ticked_and_stored() {
        let wb_only = ticks(false, false, true, false, false, true);
        let p = plan(C1Mode::C1ToC1, wb_only, offsets(0.0, 0, 900, 90, 0, 0), None);
        let got = preset::costyle_white_balance(&convert(&p, COSTYLE, None).unwrap()).unwrap();
        assert_eq!(got, (Some(4721.0), Some(50.0)), "-6 + 90 kẹp ở 50");
        let bare = r#"<SL><E K="Exposure" V="0.5" /></SL>"#;
        assert_eq!(convert(&p, bare, None).unwrap(), bare, "không tự đặt White Balance");

        let unticked = C1Checks { wb: false, ..all_but_rotation() };
        let p = plan(C1Mode::C1ToC1, unticked, offsets(0.0, 0, 900, 90, 0, 0), None);
        assert_eq!(convert(&p, COSTYLE, None).unwrap(), COSTYLE);
    }

    #[test]
    fn c1_to_c1_clamps_to_what_capture_one_allows() {
        let p =
            plan(C1Mode::C1ToC1, ticks(true, false, false, false, true, false), offsets(5.0, 0, 0, 0, 0, -300), None);
        let got = preset::parse_costyle(&convert(&p, COSTYLE, None).unwrap()).unwrap();
        assert_eq!((got.exposure, got.saturation), (Some(4.0), Some(-100.0)));
    }

    #[test]
    fn c1_to_c1_only_accepts_styles() {
        let p = plan(C1Mode::C1ToC1, all_but_rotation(), offsets(0.1, 0, 0, 0, 0, 0), None);
        assert_eq!(convert(&p, COS, None), Err(PresetError::MissingElement("SL")), ".cos không còn là nguồn C1 → C1");
    }

    // ----- LR → LR ------------------------------------------------------------------------------------------------

    #[test]
    fn lr_to_lr_shifts_the_values_and_clamps_white_balance() {
        let p = plan(C1Mode::LrToLr, all_but_rotation(), offsets(0.25, 9, 300, -160, -30, 10), None);
        let got = xmp_values(&convert(&p, XMP, None).unwrap());
        assert_eq!(got.exposure, Some(0.75));
        assert_eq!(got.saturation, Some(5.0));
        assert_eq!(got.shadows, Some(-20.0));
        assert_eq!(got.white_balance, Some(WhiteBalance { temperature: 5800.0, tint: -150.0 }), "0 - 160 kẹp về -150");
        let hot = plan(
            C1Mode::LrToLr,
            ticks(false, false, true, false, false, false),
            offsets(0.0, 0, 60_000, 400, 0, 0),
            None,
        );
        let got = xmp_values(&convert(&hot, XMP, None).unwrap());
        assert_eq!(got.white_balance, Some(WhiteBalance { temperature: 50000.0, tint: 150.0 }));
        let cold = plan(
            C1Mode::LrToLr,
            ticks(false, false, true, false, false, false),
            offsets(0.0, 0, -20_000, 0, 0, 0),
            None,
        );
        assert_eq!(xmp_values(&convert(&cold, XMP, None).unwrap()).white_balance.unwrap().temperature, 2000.0);
    }

    #[test]
    fn lr_to_lr_never_touches_brightness_or_rotation() {
        let template = xmp_with_brightness("+7");
        let p = plan(C1Mode::LrToLr, ticks(false, true, false, false, false, true), offsets(0.0, 30, 0, 0, 0, 0), None);
        assert_eq!(convert(&p, &template, None).unwrap(), template, "Brightness bị khoá, Rotation không áp dụng");
    }

    #[test]
    fn lr_to_lr_skips_white_balance_the_file_does_not_have_but_still_edits_the_rest() {
        let no_wb = XMP.replace("   crs:Temperature=\"5500\"\n", "");
        let p = plan(C1Mode::LrToLr, all_but_rotation(), offsets(1.0, 0, 500, 5, 0, 0), None);
        let got = xmp_values(&convert(&p, &no_wb, None).unwrap());
        assert_eq!(got.exposure, Some(1.5));
        assert_eq!(got.white_balance, None);
    }

    #[test]
    fn lr_to_lr_reports_missing_attributes_and_bad_files() {
        let no_exposure = XMP.replace("   crs:Exposure2012=\"+0.50\"\n", "");
        let p = plan(C1Mode::LrToLr, all_but_rotation(), none(), None);
        // Thiếu Exposure thì coi là 0 khi cộng, nhưng thuộc tính bắt buộc phải có để ghi vào.
        assert_eq!(convert(&p, &no_exposure, None), Err(PresetError::MissingAttribute("crs:Exposure2012".into())));
        assert!(matches!(convert(&p, "không phải xml", None), Err(PresetError::Xml(_))));
    }

    #[test]
    fn a_run_with_all_offsets_at_zero_changes_nothing() {
        for (mode, source) in [(C1Mode::C1ToC1, COSTYLE), (C1Mode::LrToLr, XMP)] {
            let p = plan(mode, all_but_rotation(), none(), None);
            assert_eq!(convert(&p, source, None).unwrap(), source, "{mode:?}");
        }
    }

    // ----- ghi cả lô ------------------------------------------------------------------------------------------------

    fn item(name: &str, data: &str) -> BatchItem {
        BatchItem { filename: name.into(), cos_data: data.into() }
    }

    fn server_ok(name: &str, xmp: &str) -> ItemResult {
        ItemResult { filename: name.into(), ok: true, message: None, content: Some(xmp.into()) }
    }

    fn c1_to_lr_writer<'a>(out: &'a Path, backup: &'a Path) -> Writer<'a> {
        Writer::new(Output { mode: C1Mode::C1ToLr, src_folder: out, out_dir: out, backup_dir: backup })
    }

    #[test]
    fn process_local_writes_the_converted_file_or_reports_why_not() {
        let dir = tempfile::tempdir().unwrap();
        let backup = dir.path().join("backup");
        let template = XMP.to_string();
        let p = plan(
            C1Mode::C1ToLr,
            C1Checks { wb: false, ..all_but_rotation() },
            offsets(0.3, 0, 0, 0, 0, 0),
            Some(&template),
        );
        let mut writer = c1_to_lr_writer(dir.path(), &backup);

        let ok = process_local(&p, &mut writer, &item("IMG_1_ARW.cos", COS));
        assert_eq!(
            ok,
            ItemOutcome::Converted { src: "IMG_1_ARW.cos".into(), dst: "IMG_1.xmp".into(), backed_up: false }
        );
        let written = fs::read_to_string(dir.path().join("IMG_1.xmp")).unwrap().replace("\r\n", "\n");
        assert_eq!(xmp_values(&written).exposure, Some(0.0));

        let bad = process_local(&p, &mut writer, &item("B.cos", "rác"));
        assert!(
            matches!(bad, ItemOutcome::Unprocessable { ref name, error: PresetError::Xml(_) } if name == "B.cos"),
            "{bad:?}"
        );
        assert!(!dir.path().join("B.xmp").exists(), "file lỗi không tạo file");
    }

    #[test]
    fn server_white_balance_is_merged_into_the_locally_converted_template() {
        let dir = tempfile::tempdir().unwrap();
        let backup = dir.path().join("backup");
        let p = plan(C1Mode::C1ToLr, all_but_rotation(), offsets(0.3, 0, 100, 0, 0, 0), Some(XMP));
        let mut writer = c1_to_lr_writer(dir.path(), &backup);
        let sources = [item("A.cos", COS)];
        // XMP do server trả về: chỉ Temperature/Tint được dùng, mọi thứ khác (ở đây cố tình sai) bị bỏ qua.
        let from_server = XMP
            .replace(r#"crs:Temperature="5500""#, r#"crs:Temperature="4321""#)
            .replace(r#"crs:Tint="+0""#, r#"crs:Tint="-9""#)
            .replace(r#"crs:Exposure2012="+0.50""#, r#"crs:Exposure2012="+4.00""#);

        let outcome = process_with_server_wb(&p, &mut writer, &sources, &server_ok("A.cos", &from_server));
        assert!(outcome.is_ok(), "{outcome:?}");
        let written = fs::read_to_string(dir.path().join("A.xmp")).unwrap().replace("\r\n", "\n");
        let got = xmp_values(&written);
        assert_eq!(got.white_balance, Some(WhiteBalance { temperature: 4321.0, tint: -9.0 }));
        assert_eq!(got.exposure, Some(0.0), "Exposure tính ở máy từ .cos (AL -0.3 + 0.3), không lấy của server");
    }

    #[test]
    fn server_results_that_cannot_be_used_never_touch_the_disk() {
        let dir = tempfile::tempdir().unwrap();
        let backup = dir.path().join("backup");
        let p = plan(C1Mode::C1ToLr, all_but_rotation(), none(), Some(XMP));
        let mut writer = c1_to_lr_writer(dir.path(), &backup);
        let sources = [item("A.cos", COS), item("B.cos", "rác")];
        let run = |writer: &mut Writer<'_>, result: ItemResult| process_with_server_wb(&p, writer, &sources, &result);

        let failed = ItemResult { filename: "A.cos".into(), ok: false, message: Some("hỏng".into()), content: None };
        assert_eq!(
            run(&mut writer, failed),
            ItemOutcome::ServerError { name: "A.cos".into(), message: Some("hỏng".into()) }
        );
        for content in [None, Some(String::new())] {
            let empty = ItemResult { filename: "A.cos".into(), ok: true, message: None, content };
            assert_eq!(run(&mut writer, empty), ItemOutcome::EmptyContent { name: "A.cos".into() });
        }
        for name in ["../evil.cos", "sub\\a.cos", "C:\\x.cos", "", "khong_gui.cos"] {
            assert_eq!(
                run(&mut writer, server_ok(name, XMP)),
                ItemOutcome::BadName { name: name.into() },
                "{name:?}: tên không an toàn hoặc không có trong lô đã gửi"
            );
        }
        let no_wb = XMP.replace("   crs:Temperature=\"5500\"\n", "");
        assert_eq!(run(&mut writer, server_ok("A.cos", &no_wb)), ItemOutcome::NoServerWb { name: "A.cos".into() });
        assert!(matches!(
            run(&mut writer, server_ok("A.cos", "không phải xml")),
            ItemOutcome::Unprocessable { error: PresetError::Xml(_), .. }
        ));
        // Server nói ổn nhưng `.cos` ở máy hỏng: không tạo file.
        assert!(matches!(
            run(&mut writer, server_ok("B.cos", XMP)),
            ItemOutcome::Unprocessable { ref name, error: PresetError::Xml(_) } if name == "B.cos"
        ));
        assert!(fs::read_dir(dir.path()).unwrap().next().is_none(), "không file nào được ghi");
    }
}
