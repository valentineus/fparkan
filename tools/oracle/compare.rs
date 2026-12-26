use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;
use std::process::{Child, Command, Stdio};

// This module is shared by test crates that may only need one calling convention.
#[allow(dead_code)]
pub(crate) fn compare(
    module: &str,
    entry: u32,
    memory_rva: u32,
    inputs: &[Vec<u8>],
    rust: impl Fn(&mut [u8]) -> u32,
) {
    compare_with_abi(module, entry, memory_rva, None, inputs, rust);
}

#[allow(dead_code)]
pub(crate) fn compare_abi(
    module: &str,
    entry: u32,
    memory_rva: u32,
    abi: &str,
    inputs: &[Vec<u8>],
    rust: impl Fn(&mut [u8]) -> u32,
) {
    compare_with_abi(module, entry, memory_rva, Some(abi), inputs, rust);
}

/// EAX and the output packet of the original for every input, in order.
#[allow(dead_code)]
pub(crate) fn original_results(
    module: &str,
    entry: u32,
    memory_rva: u32,
    abi: &str,
    inputs: &[Vec<u8>],
) -> Vec<(u32, Vec<u8>)> {
    let label = format!("{module} RVA {entry:#010x}");
    assert!(!inputs.is_empty(), "{label}: no oracle input vectors");
    let stdout = run_original(module, entry, memory_rva, Some(abi), inputs)
        .unwrap_or_else(|error| panic!("{label}: {error}"));
    let results: Vec<_> = stdout.lines().collect();
    assert_eq!(
        results.len(),
        inputs.len(),
        "{label}: wrong result count from the original"
    );
    inputs
        .iter()
        .zip(results)
        .enumerate()
        .map(|(i, (input, line))| parse_result(line, input.len(), &format!("{label}, input {i}")))
        .collect()
}

/// Run a standalone binary fixture for a void call. Every packet contains
/// either a request followed by output space or one in-place request/reply.
/// Only request bytes travel to the child. In both cases compare the full
/// resulting packet in the same format as `original_results`.
#[allow(dead_code)]
pub(crate) fn standalone_results(
    mut command: Command,
    request_size: usize,
    response_size: usize,
    inputs: &[Vec<u8>],
) -> Vec<(u32, Vec<u8>)> {
    let exe = Path::new(command.get_program()).to_owned();
    let name = exe.display();
    assert!(!inputs.is_empty() && request_size != 0 && response_size != 0);
    let size = inputs[0].len();
    assert!(
        size == request_size + response_size || (size == request_size && size == response_size),
        "{name}: invalid packet size {size}"
    );
    assert!(
        inputs.iter().all(|packet| packet.len() == size),
        "{name}: mixed packet sizes"
    );
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("{name}: {error}"));
    let stdin = child.stdin.take().expect("piped oracle stdin");
    // Drain both output streams while feeding batches larger than a pipe.
    let (output, written) = std::thread::scope(|scope| {
        let writer = scope.spawn(move || {
            let mut sink = std::io::BufWriter::new(stdin);
            for input in inputs {
                sink.write_all(&input[..request_size])?;
            }
            sink.flush()
        });
        (
            child.wait_with_output(),
            writer.join().expect("oracle writer"),
        )
    });
    let output = output.unwrap_or_else(|error| panic!("{name}: {error}"));
    assert!(
        output.status.success(),
        "{name}: exited {} after {} bytes: {}",
        output.status,
        output.stdout.len(),
        String::from_utf8_lossy(&output.stderr)
    );
    written.unwrap_or_else(|error| panic!("{name}: could not write batch: {error}"));
    assert_eq!(
        output.stdout.len(),
        inputs.len() * response_size,
        "{name}: wrong reply size"
    );
    inputs
        .iter()
        .zip(output.stdout.chunks_exact(response_size))
        .map(|(input, reply)| {
            let mut packet = Vec::with_capacity(size);
            packet.extend_from_slice(&input[..size - response_size]);
            packet.extend_from_slice(reply);
            (0, packet)
        })
        .collect()
}

fn compare_with_abi(
    module: &str,
    entry: u32,
    memory_rva: u32,
    abi: Option<&str>,
    inputs: &[Vec<u8>],
    rust: impl Fn(&mut [u8]) -> u32,
) {
    let label = format!("{module} RVA {entry:#010x}");
    assert!(!inputs.is_empty(), "{label}: no oracle input vectors");
    let stdout = run_original(module, entry, memory_rva, abi, inputs)
        .unwrap_or_else(|error| panic!("{label}: {error}"));
    let results: Vec<_> = stdout.lines().collect();
    assert_eq!(
        results.len(),
        inputs.len(),
        "{label}: wrong result count from the original"
    );

    for (input, line) in inputs.iter().zip(results) {
        let context = format!("{label}, input {}", hex(input));
        let (original_return, original_memory) = parse_result(line, input.len(), &context);
        let mut memory = input.clone();
        let result = rust(&mut memory);
        check_bytes(
            "return",
            &result.to_le_bytes(),
            &original_return.to_le_bytes(),
            &context,
        );
        check_bytes("memory", &memory, &original_memory, &context);
    }
}

fn run_original(
    module: &str,
    entry: u32,
    memory_rva: u32,
    abi: Option<&str>,
    inputs: &[Vec<u8>],
) -> Result<String, String> {
    let mut request = String::new();
    for input in inputs {
        writeln!(request, "{}", hex(input)).expect("writing hex to a String");
    }
    // Only the non-relocatable EXE can report ERROR_INVALID_ADDRESS before the first call.
    let mut retries = 16;
    let (written, output) = loop {
        let mut child = start_original(module, entry, memory_rva, abi)?;
        let written = child
            .stdin
            .take()
            .expect("piped stdin")
            .write_all(request.as_bytes());
        let output = child
            .wait_with_output()
            .map_err(|error| format!("PowerShell wait failed: {error}"))?;
        if module == "iron_3d.exe"
            && output.status.code() == Some(487)
            && output.stdout.is_empty()
            && written.is_ok()
            && retries > 0
        {
            retries -= 1;
            continue;
        }
        break (written, output);
    };
    if !output.status.success() {
        return Err(format!(
            "PowerShell exited with {}\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    written.map_err(|error| format!("could not write oracle input: {error}"))?;
    String::from_utf8(output.stdout).map_err(|error| format!("invalid oracle stdout: {error}"))
}

fn start_original(
    module: &str,
    entry: u32,
    memory_rva: u32,
    abi: Option<&str>,
) -> Result<Child, String> {
    let system_root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let powershell =
        Path::new(&system_root).join(r"SysWOW64\WindowsPowerShell\v1.0\powershell.exe");
    let script =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/oracle/InvokeOriginal.ps1");
    let gog_root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(&powershell);
    command
        .args(["-NoProfile", "-NonInteractive", "-File"])
        .arg(script)
        .args(["-Module", module, "-Entry", &format!("{entry:08x}")])
        .args(["-MemoryRva", &format!("{memory_rva:08x}"), "-GogRoot"])
        .arg(gog_root);
    if let Some(abi) = abi {
        command.args(["-Abi", abi]);
    }
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("could not launch {}: {error}", powershell.display()))
}

fn parse_result(line: &str, len: usize, context: &str) -> (u32, Vec<u8>) {
    let (result, memory) = line
        .split_once('\t')
        .unwrap_or_else(|| panic!("{context}: invalid oracle result {line:?}"));
    assert!(
        result.len() == 8 && result.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "{context}: invalid hexadecimal return value {result:?}"
    );
    assert!(
        memory.len() == len * 2 && memory.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "{context}: invalid hexadecimal memory {memory:?}, expected {len} bytes"
    );
    let result = u32::from_str_radix(result, 16).expect("validated eight hex digits");
    let memory = (0..memory.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&memory[i..i + 2], 16).expect("validated hex byte"))
        .collect();
    (result, memory)
}

fn check_bytes(field: &str, rust: &[u8], original: &[u8], context: &str) {
    for (offset, (&actual, &expected)) in rust.iter().zip(original).enumerate() {
        assert_eq!(
            actual, expected,
            "{context}, {field} offset {offset:#x}: original {expected:#04x}, Rust {actual:#04x}"
        );
    }
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    let mut hex = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(hex, "{byte:02x}").expect("writing hex to a String");
    }
    hex
}
