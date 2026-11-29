use std::collections::HashMap;
use thiserror::Error;

pub const OP_PRINT_JOB: u16 = 0x0002;
pub const OP_VALIDATE_JOB: u16 = 0x0004;
pub const OP_CREATE_JOB: u16 = 0x0005;
pub const OP_SEND_DOCUMENT: u16 = 0x0006;
pub const OP_GET_PRINTER_ATTRIBUTES: u16 = 0x000B;

pub const STATUS_OK: u16 = 0x0000;
pub const STATUS_CLIENT_ERROR_BAD_REQUEST: u16 = 0x0400;

pub const TAG_OPERATION_ATTRS: u8 = 0x01;
pub const TAG_JOB_ATTRS: u8 = 0x02;
pub const TAG_END_OF_ATTRS: u8 = 0x03;
pub const TAG_PRINTER_ATTRS: u8 = 0x04;

pub const VAL_INTEGER: u8 = 0x21;
pub const VAL_BOOLEAN: u8 = 0x22;
pub const VAL_ENUM: u8 = 0x23;
pub const VAL_TEXT_WITHOUT_LANG: u8 = 0x41;
pub const VAL_NAME_WITHOUT_LANG: u8 = 0x42;
pub const VAL_KEYWORD: u8 = 0x44;
pub const VAL_URI: u8 = 0x45;
pub const VAL_CHARSET: u8 = 0x47;
pub const VAL_NATURAL_LANG: u8 = 0x48;
pub const VAL_MIME_MEDIA_TYPE: u8 = 0x49;

#[derive(Debug, Error)]
pub enum IppCodecError {
    #[error("Truncated IPP packet")]
    Truncated,
    #[error("Missing end-of-attributes tag")]
    MissingEndTag,
}

#[derive(Debug, Clone)]
pub enum IppValue {
    Integer(i32),
    Boolean(bool),
    Enum(i32),
    String(String),
}

#[derive(Debug, Clone)]
pub struct IppRequest {
    pub version_major: u8,
    pub version_minor: u8,
    pub operation_id: u16,
    pub request_id: u32,
    pub attributes: HashMap<String, Vec<IppValue>>,
    pub payload: Vec<u8>,
}

pub fn parse_ipp_request(data: &[u8]) -> Result<IppRequest, IppCodecError> {
    if data.len() < 8 {
        return Err(IppCodecError::Truncated);
    }
    let version_major = data[0];
    let version_minor = data[1];
    let operation_id = u16::from_be_bytes([data[2], data[3]]);
    let request_id = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);

    let mut pos = 8;
    let mut attributes: HashMap<String, Vec<IppValue>> = HashMap::new();
    let mut current_name: Option<String> = None;
    let mut found_end = false;

    while pos < data.len() {
        let tag = data[pos];
        pos += 1;

        if tag == TAG_END_OF_ATTRS {
            found_end = true;
            break;
        }
        // Delimiter tags (0x00..=0x0F) start a new attribute group
        if tag <= 0x0F {
            current_name = None;
            continue;
        }

        if pos + 2 > data.len() {
            return Err(IppCodecError::Truncated);
        }
        let name_len = u16::from_be_bytes([data[pos], data[pos + 1]]) as usize;
        pos += 2;
        if pos + name_len + 2 > data.len() {
            return Err(IppCodecError::Truncated);
        }
        let name = if name_len > 0 {
            let s = String::from_utf8_lossy(&data[pos..pos + name_len]).to_string();
            current_name = Some(s.clone());
            s
        } else {
            current_name.clone().unwrap_or_default()
        };
        pos += name_len;

        let val_len = u16::from_be_bytes([data[pos], data[pos + 1]]) as usize;
        pos += 2;
        if pos + val_len > data.len() {
            return Err(IppCodecError::Truncated);
        }
        let val_bytes = &data[pos..pos + val_len];
        pos += val_len;

        let parsed_val = match tag {
            VAL_INTEGER if val_len == 4 => {
                IppValue::Integer(i32::from_be_bytes(val_bytes.try_into().unwrap()))
            }
            VAL_ENUM if val_len == 4 => {
                IppValue::Enum(i32::from_be_bytes(val_bytes.try_into().unwrap()))
            }
            VAL_BOOLEAN if val_len == 1 => IppValue::Boolean(val_bytes[0] != 0),
            _ => IppValue::String(String::from_utf8_lossy(val_bytes).to_string()),
        };

        if !name.is_empty() {
            attributes.entry(name).or_default().push(parsed_val);
        }
    }

    if !found_end {
        return Err(IppCodecError::MissingEndTag);
    }

    Ok(IppRequest {
        version_major,
        version_minor,
        operation_id,
        request_id,
        attributes,
        payload: data[pos..].to_vec(),
    })
}

pub struct IppResponseBuilder {
    buf: Vec<u8>,
}

impl IppResponseBuilder {
    pub fn new(version_major: u8, version_minor: u8, status_code: u16, request_id: u32) -> Self {
        let mut buf = Vec::with_capacity(256);
        buf.push(version_major);
        buf.push(version_minor);
        buf.extend_from_slice(&status_code.to_be_bytes());
        buf.extend_from_slice(&request_id.to_be_bytes());
        buf.push(TAG_OPERATION_ATTRS);
        let mut me = Self { buf };
        me.attr_str(VAL_CHARSET, "attributes-charset", "utf-8");
        me.attr_str(VAL_NATURAL_LANG, "attributes-natural-language", "en-us");
        me
    }

    pub fn begin_group(&mut self, group_tag: u8) {
        self.buf.push(group_tag);
    }

    pub fn attr_str(&mut self, value_tag: u8, name: &str, value: &str) {
        self.buf.push(value_tag);
        self.buf.extend_from_slice(&(name.len() as u16).to_be_bytes());
        self.buf.extend_from_slice(name.as_bytes());
        self.buf.extend_from_slice(&(value.len() as u16).to_be_bytes());
        self.buf.extend_from_slice(value.as_bytes());
    }

    pub fn attr_i32(&mut self, value_tag: u8, name: &str, value: i32) {
        self.buf.push(value_tag);
        self.buf.extend_from_slice(&(name.len() as u16).to_be_bytes());
        self.buf.extend_from_slice(name.as_bytes());
        self.buf.extend_from_slice(&4u16.to_be_bytes());
        self.buf.extend_from_slice(&value.to_be_bytes());
    }

    pub fn attr_bool(&mut self, name: &str, value: bool) {
        self.buf.push(VAL_BOOLEAN);
        self.buf.extend_from_slice(&(name.len() as u16).to_be_bytes());
        self.buf.extend_from_slice(name.as_bytes());
        self.buf.extend_from_slice(&1u16.to_be_bytes());
        self.buf.push(if value { 1 } else { 0 });
    }

    pub fn finish(mut self) -> Vec<u8> {
        self.buf.push(TAG_END_OF_ATTRS);
        self.buf
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_parse_ipp_print_job() {
        let mut pkt = vec![2, 0, 0x00, 0x02, 0, 0, 0, 42, TAG_OPERATION_ATTRS];
        // job-name = "test.pdf"
        pkt.push(VAL_NAME_WITHOUT_LANG);
        pkt.extend_from_slice(&8u16.to_be_bytes());
        pkt.extend_from_slice(b"job-name");
        pkt.extend_from_slice(&8u16.to_be_bytes());
        pkt.extend_from_slice(b"test.pdf");
        pkt.push(TAG_END_OF_ATTRS);
        pkt.extend_from_slice(b"%PDF-1.7");

        let req = parse_ipp_request(&pkt).unwrap();
        assert_eq!(req.operation_id, OP_PRINT_JOB);
        assert_eq!(req.request_id, 42);
        assert_eq!(req.payload, b"%PDF-1.7");
        assert!(req.attributes.contains_key("job-name"));
    }
}
