//! Just enough of the protobuf wire format to read Grok 2's records: numbered fields that are
//! an integer or bytes. The fields' meanings are the reader's business.

pub(super) enum Value<'a> {
    Number(u64),
    Bytes(&'a [u8]),
    /// A fixed-width number; no field read here is one.
    Fixed,
}

/// One record's fields, in order. `None` when `bytes` is not a record.
pub(super) struct Record<'a>(Vec<(u64, Value<'a>)>);

impl<'a> Record<'a> {
    pub(super) fn parse(mut bytes: &'a [u8]) -> Option<Self> {
        let mut fields = Vec::new();
        while !bytes.is_empty() {
            let key = varint(&mut bytes)?;
            let value = match key & 7 {
                0 => Value::Number(varint(&mut bytes)?),
                1 => take(&mut bytes, 8).map(|_| Value::Fixed)?,
                2 => {
                    let length = varint(&mut bytes)?;
                    Value::Bytes(take(&mut bytes, usize::try_from(length).ok()?)?)
                }
                5 => take(&mut bytes, 4).map(|_| Value::Fixed)?,
                _ => return None,
            };
            fields.push((key >> 3, value));
        }
        Some(Self(fields))
    }

    /// Every bytes value of field `number`, in order.
    pub(super) fn all(&self, number: u64) -> impl DoubleEndedIterator<Item = &'a [u8]> + '_ {
        self.0.iter().filter_map(move |(field, value)| match value {
            Value::Bytes(bytes) if *field == number => Some(*bytes),
            _ => None,
        })
    }

    pub(super) fn bytes(&self, number: u64) -> Option<&'a [u8]> {
        self.all(number).next_back()
    }

    pub(super) fn text(&self, number: u64) -> Option<&'a str> {
        std::str::from_utf8(self.bytes(number)?).ok()
    }

    pub(super) fn number(&self, number: u64) -> Option<u64> {
        self.0.iter().rev().find_map(|(field, value)| match value {
            Value::Number(value) if *field == number => Some(*value),
            _ => None,
        })
    }

    pub(super) fn flag(&self, number: u64) -> bool {
        self.number(number).is_some_and(|value| value != 0)
    }
}

fn take<'a>(bytes: &mut &'a [u8], count: usize) -> Option<&'a [u8]> {
    let (head, rest) = bytes.split_at_checked(count)?;
    *bytes = rest;
    Some(head)
}

fn varint(bytes: &mut &[u8]) -> Option<u64> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let (byte, rest) = bytes.split_first()?;
        *bytes = rest;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_are_read_by_number_and_a_cut_record_is_none() {
        // 1: 150, 2: "hi", 3: fixed32, 2: "ho"
        let bytes = [8, 0x96, 1, 18, 2, b'h', b'i', 29, 0, 0, 0, 0, 18, 2, b'h', b'o'];
        let read = |bytes| Record::parse(bytes).map(|r| (r.number(1), r.all(2).count(), r.text(2)));
        assert_eq!(read(&bytes), Some((Some(150), 2, Some("ho"))), "the last value of a field counts");
        assert_eq!(read(&bytes[..15]), None, "the last value is cut");
        assert_eq!(read(&[0xff; 11]), None, "a varint has an end");
        assert_eq!(read(&[]), Some((None, 0, None)), "an empty record is a record");
    }
}
