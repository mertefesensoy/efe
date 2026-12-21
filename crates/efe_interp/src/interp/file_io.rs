//! Dispatch and runtime effect guard for the whole-file operations.

use std::path::Path;
use std::rc::Rc;

use efe_ir::{Builtin, Op, ValueId};
use efe_parser::{Dtype, Span};
use efe_resolve::effects::FileEffectContext;

use super::{Frame, Interp, R, Site};
use crate::error::Fail;
use crate::file_io::{self, ReadError};
use crate::value::{Data, Fields, Tensor, Value};

impl Interp<'_, '_> {
    // Keep the dispatcher's recursive frame small.
    #[inline(never)]
    pub(super) fn file_op(
        &mut self,
        frame: &mut Frame,
        op: &Op,
        builtin: Builtin,
        args: &[ValueId],
    ) -> R<Value> {
        let at = op.span;
        let context = if self.initializing {
            Some(FileEffectContext::ModuleInitializer)
        } else if self.tape.is_some() {
            Some(FileEffectContext::Differentiated)
        } else {
            None
        };
        if let Some(context) = context {
            let fail = Fail::new(context.message());
            let fail = match context.hint() {
                Some(hint) => fail.hint(hint),
                None => fail,
            };
            return Err(self.fail(fail, at));
        }

        let mut args = args.iter();
        let Some(path) = args.next() else {
            return Err(self.internal("file operation has no path", at));
        };
        let Value::Str(path) = self.get(frame, *path, at)? else {
            return Err(self.fail(
                Fail::new(format!("`{}` takes a path as a str", builtin.name())),
                at,
            ));
        };
        let result = match builtin {
            Builtin::ReadText => file_io::read_text(&path)
                .map(|text| Value::Str(Rc::new(text)))
                .map_err(FileError::Read),
            Builtin::ReadBytes => std::fs::read(&*path)
                .map(|bytes| Value::Tensor(Tensor::new(vec![bytes.len()], Data::U8(bytes))))
                .map_err(|err| FileError::Read(ReadError::Io(err))),
            Builtin::WriteText | Builtin::WriteBytes => {
                let Some(data) = args.next() else {
                    return Err(self.internal("file write has no data", at));
                };
                let value = self.get(frame, *data, at)?;
                self.write_file(builtin, &path, &value, at)?
            }
            _ => return Err(self.internal("expected a file operation", at)),
        };
        let (tag, value) = match result {
            Ok(value) => ("Ok", value),
            Err(err) => ("Err", self.file_error(path, err, at)?),
        };
        let site = self.types.closed(&op.ty).map_or(Site::Dynamic, Site::Enum);
        self.file_variant("Result", tag, Fields::One([value]), &site, at)
    }

    fn write_file(
        &self,
        builtin: Builtin,
        path: &str,
        value: &Value,
        at: Span,
    ) -> R<Result<Value, FileError>> {
        let bytes;
        let data = match (builtin, value) {
            (Builtin::WriteText, Value::Str(text)) => text.as_bytes(),
            (Builtin::WriteBytes, Value::Tensor(t)) if t.rank() == 1 => {
                bytes = t.data();
                let Data::U8(data) = &*bytes else {
                    return Err(
                        self.fail(Fail::new("`write_bytes` takes data as a tensor[u8; _]"), at)
                    );
                };
                data.as_slice()
            }
            (Builtin::WriteText, _) => {
                return Err(self.fail(Fail::new("`write_text` takes data as a str"), at));
            }
            _ => {
                return Err(self.fail(Fail::new("`write_bytes` takes data as a tensor[u8; _]"), at));
            }
        };
        Ok(file_io::write(Path::new(path), data)
            .map(|()| unsigned(data.len()))
            .map_err(FileError::Write))
    }

    fn file_error(&self, path: Rc<String>, error: FileError, at: Span) -> R<Value> {
        let (tag, err) = match error {
            FileError::Read(ReadError::Io(err)) => ("Read", err),
            FileError::Write(err) => ("Write", err),
            FileError::Read(ReadError::InvalidUtf8(offset)) => {
                return self.file_variant(
                    "FileIoError",
                    "InvalidUtf8",
                    Fields::Two([Value::Str(path), unsigned(offset)]),
                    &Site::Dynamic,
                    at,
                );
            }
        };
        let kind = self.file_variant(
            "FileIoKind",
            file_io::error_kind(&path, &err),
            Fields::Empty,
            &Site::Dynamic,
            at,
        )?;
        let message = Value::Str(Rc::new(err.to_string()));
        self.file_variant(
            "FileIoError",
            tag,
            vec![Value::Str(path), kind, message].into(),
            &Site::Dynamic,
            at,
        )
    }

    fn file_variant(
        &self,
        name: &str,
        tag: &str,
        fields: Fields,
        site: &Site,
        at: Span,
    ) -> R<Value> {
        let layout = self
            .m
            .prelude_enum(name)
            .ok_or_else(|| self.internal("missing file operation enum layout", at))?;
        let variant = layout
            .variants
            .iter()
            .position(|v| v.name == tag)
            .ok_or_else(|| self.internal("missing file operation variant", at))?;
        self.construct_enum(layout.def, variant as u32, fields, site, at)
    }
}

enum FileError {
    Read(ReadError),
    Write(std::io::Error),
}

fn unsigned(number: usize) -> Value {
    Value::Tensor(Tensor::integer(Dtype::U64, number as i128).expect("a byte count fits u64"))
}
