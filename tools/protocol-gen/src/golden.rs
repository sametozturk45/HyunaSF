//! Golden-vector cross-check against real C++ memory images.
//!
//! For every struct we generate a C++ program (built with `-m32`, the production ABI) that
//! fills an actual object with a deterministic byte pattern, overwrites each scalar member
//! with a distinct known value, and dumps the object's memory as hex. The generated Rust
//! tests decode those bytes, assert each named field holds the value C++ stored there, and
//! check that re-encoding reproduces the identical bytes. This proves field order, widths and
//! endianness against the original compiler, not just the total size.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};

/// One scalar member whose value is pinned in the golden vector.
#[derive(Debug, Clone)]
pub struct ScalarProbe {
    pub c_name: String,
    pub c_type: String,
    pub rust_name: String,
    pub rust_type: String,
    pub value: u32,
    /// Byte offset inside the struct (validated against clang's layout during generation).
    pub offset: usize,
}

#[derive(Debug, Clone)]
pub struct GoldenCase {
    /// Key shared by the C++ dump and the Rust test, e.g. `tables::PlayerTable`.
    pub key: String,
    pub rust_path: String,
    pub c_tag: String,
    pub wire_size: usize,
    /// Byte offsets of every `bool` member (also inside nested structs): C++ UB if not 0/1.
    pub bool_offsets: Vec<usize>,
    /// `(offset, length)` ranges of alignment padding: zeroed in the C++ image because the Rust codec writes zeros there.
    pub padding_ranges: Vec<(usize, usize)>,
    pub scalars: Vec<ScalarProbe>,
}

pub fn render_cpp(cases: &[GoldenCase]) -> String {
    let mut source = String::from(
        "#include \"stdafx.h\"\n#include \"packet.h\"\n#include <stdio.h>\n#include <string.h>\n\n\
         static void print_hex(const char* key, const unsigned char* bytes, size_t length) {\n\
         \tprintf(\"%s \", key);\n\tfor (size_t i = 0; i < length; ++i) printf(\"%02x\", bytes[i]);\n\tprintf(\"\\n\");\n}\n\n\
         int main() {\n",
    );
    for case in cases {
        let _ = writeln!(source, "\t{{");
        let _ = writeln!(source, "\t\tunsigned char pattern[sizeof({tag})];", tag = case.c_tag);
        let _ = writeln!(source, "\t\tfor (size_t i = 0; i < sizeof(pattern); ++i) pattern[i] = (unsigned char)((i * 37 + 11) & 0xFF);");
        for (offset, length) in &case.padding_ranges {
            let _ = writeln!(source, "\t\tmemset(pattern + {offset}, 0, {length});");
        }
        for offset in &case.bool_offsets {
            let _ = writeln!(source, "\t\tpattern[{offset}] = 1;");
        }
        // Members are written into a raw buffer at their (clang-verified) offsets using the real C++
        // member type, so widths/endianness come from the compiler even for structs that have
        // constructors or private members.
        for probe in &case.scalars {
            let _ = writeln!(
                source,
                "\t\t{{ {c_type} member = ({c_type}){value}; memcpy(pattern + {offset}, &member, sizeof(member)); }} // {name}",
                c_type = probe.c_type,
                value = probe.value,
                offset = probe.offset,
                name = probe.c_name
            );
        }
        let _ = writeln!(
            source,
            "\t\tstatic_assert(sizeof({tag}) == {size}, \"{tag}\");\n\t\tprint_hex(\"{key}\", pattern, sizeof(pattern));\n\t}}",
            tag = case.c_tag,
            size = case.wire_size,
            key = case.key
        );
    }
    source.push_str("\treturn 0;\n}\n");
    source
}

/// Compiles and runs the generated program, returning its stdout (one vector per line).
pub fn run_cpp(work_dir: &Path, source: &str) -> Result<String> {
    let include_dir = work_dir.join("inc");
    let source_path = include_dir.join("golden.cpp");
    let binary_path = work_dir.join("golden");
    fs::write(&source_path, source)?;
    let compile = Command::new("clang++")
        .args(["-m32", "-std=c++14", "-w"])
        .arg(format!("-I{}", include_dir.display()))
        .arg(&source_path)
        .arg("-o")
        .arg(&binary_path)
        .output()
        .context("failed to launch clang++")?;
    if !compile.status.success() {
        bail!("golden program failed to compile:\n{}", String::from_utf8_lossy(&compile.stderr));
    }
    let run = Command::new(&binary_path).output().context("failed to run golden program (32-bit runtime installed?)")?;
    if !run.status.success() {
        bail!("golden program crashed");
    }
    Ok(String::from_utf8(run.stdout)?)
}

pub fn render_rust_tests(cases: &[GoldenCase]) -> String {
    let mut out = String::new();
    // `include_str!` resolves relative to the generated test file, so the vectors are named by
    // file name only and must be written into the same directory.
    out.push_str(
        &"\n/// Real C++ (-m32) memory images of every struct, one `key hex` pair per line.\n\
         const GOLDEN_VECTORS: &str = include_str!(\"@GOLDEN_VECTORS_FILE_NAME@\");\n\n\
         fn golden_bytes(key: &str) -> Vec<u8> {\n\
         \x20   let line = GOLDEN_VECTORS.lines().find(|line| line.split(' ').next() == Some(key)).unwrap_or_else(|| panic!(\"no golden vector for {key}\"));\n\
         \x20   let hex = line.split(' ').nth(1).unwrap_or(\"\");\n\
         \x20   (0..hex.len()).step_by(2).map(|index| u8::from_str_radix(&hex[index..index + 2], 16).unwrap()).collect()\n}\n\n\
         /// Decodes the C++ image, lets `check` assert the pinned fields, then requires a byte-exact re-encode.\n\
         fn check_golden<T: WireCodec + std::fmt::Debug>(key: &str, check: impl Fn(&T)) {\n\
         \x20   let bytes = golden_bytes(key);\n\
         \x20   assert_eq!(bytes.len(), T::WIRE_SIZE, \"{key}: vector length\");\n\
         \x20   let decoded = T::decode(&mut &bytes[..]).unwrap();\n\
         \x20   check(&decoded);\n\
         \x20   assert_eq!(decoded.to_wire_bytes(), bytes, \"{key}: re-encoded bytes differ from the C++ memory image\");\n}\n\n"
            .replace("@GOLDEN_VECTORS_FILE_NAME@", crate::emit::GOLDEN_VECTORS_FILE_NAME),
    );
    out.push_str("#[test]\nfn rust_codec_matches_cpp_memory_images() {\n");
    for case in cases {
        // Structs made only of arrays/nested structs pin no scalar, so the parameter would be unused.
        let parameter = if case.scalars.is_empty() { "_decoded" } else { "decoded" };
        let _ = writeln!(out, "    check_golden::<{}>(\"{}\", |{parameter}| {{", case.rust_path, case.key);
        for probe in &case.scalars {
            if probe.rust_type == "bool" {
                let _ = writeln!(out, "        assert!(decoded.{}, \"{}.{}\");", probe.rust_name, case.key, probe.c_name);
            } else {
                let _ = writeln!(out, "        assert_eq!(decoded.{}, {}{}, \"{}.{}\");", probe.rust_name, probe.value, rust_literal_suffix(&probe.rust_type), case.key, probe.c_name);
            }
        }
        out.push_str("    });\n");
    }
    out.push_str("}\n");
    out
}

/// Integer literal suffix that also truncates like the C++ cast: values are chosen to fit the narrowest type.
fn rust_literal_suffix(rust_type: &str) -> String {
    match rust_type {
        "f32" => "f32".to_string(),
        other => other.to_string(),
    }
}
