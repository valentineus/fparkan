// Export the PE32 function ledger, including candidate entries from data pointers.
// @category FParkan

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardOpenOption;
import java.util.HexFormat;
import java.util.LinkedHashMap;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.TreeSet;
import java.util.regex.Pattern;

import ghidra.app.script.GhidraScript;
import ghidra.app.util.bin.format.pe.BaseRelocation;
import ghidra.app.util.opinion.PeLoader;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressSet;
import ghidra.program.model.address.AddressSpace;
import ghidra.program.model.listing.Function;
import ghidra.program.model.listing.Listing;
import ghidra.program.model.mem.Memory;
import ghidra.program.model.mem.MemoryBlock;
import ghidra.program.model.reloc.RelocationTable;

public class ExportLedger extends GhidraScript {
    private static final String SHA256 = "[0-9a-fA-F]{64}";

    @Override
    public void run() throws Exception {
        String[] args = getScriptArgs();
        if (args.length != 2) {
            throw new IllegalArgumentException(
                "Usage: ExportLedger.java <output-directory> <sha256-or-original-binaries.md>");
        }
        if (currentProgram == null) {
            throw new IllegalStateException("A program must be open");
        }
        checkProgram(expectedHash(args[1]));

        Path directory = Path.of(args[0]);
        Set<Address> targets = findPointerTargets();
        Map<Address, Function> original = textFunctions();
        findCodePointers(targets);
        addAuditedEntries(targets);
        Map<Address, Function> functions = discoverFunctions(targets, original);

        Path output = directory.resolve(currentProgram.getName() + ".tsv");
        writeLedger(output, functions);
        report(output, targets, original.keySet(), functions);
    }

    private String expectedHash(String hashOrPath) throws IOException {
        if (hashOrPath.matches(SHA256)) {
            return hashOrPath;
        }
        String name = currentProgram.getName();
        Pattern row = Pattern.compile("\\s*\\|\\s*`" + Pattern.quote(name) + "`\\s*\\|"
            + "\\s*\\d+\\s*\\|\\s*`(" + SHA256 + ")`\\s*\\|\\s*");
        Path path = Path.of(hashOrPath);
        String hash = null;
        for (String line : Files.readAllLines(path, StandardCharsets.UTF_8)) {
            var match = row.matcher(line);
            if (match.matches()) {
                if (hash != null) {
                    throw new IllegalArgumentException("Multiple GOG SHA-256 rows for " + name
                        + " in " + path);
                }
                hash = match.group(1);
            }
        }
        if (hash == null) {
            throw new IllegalArgumentException("No GOG SHA-256 row for " + name + " in " + path);
        }
        return hash;
    }

    private void checkProgram(String expectedHash) {
        String actualHash = currentProgram.getExecutableSHA256();
        if (!expectedHash.equalsIgnoreCase(actualHash)) {
            throw new IllegalArgumentException(
                "SHA-256 mismatch: expected " + expectedHash + ", found " + actualHash);
        }
        var language = currentProgram.getLanguage().getLanguageDescription();
        if (!PeLoader.PE_NAME.equals(currentProgram.getExecutableFormat())
                || !"x86".equals(language.getProcessor().toString())
                || language.getSize() != 32
                || currentProgram.getLanguage().isBigEndian()) {
            throw new IllegalArgumentException("Expected a little-endian x86 PE32 program");
        }
    }

    private Set<Address> findPointerTargets() throws Exception {
        Memory memory = currentProgram.getMemory();
        AddressSpace imageSpace = currentProgram.getImageBase().getAddressSpace();
        var relocations = currentProgram.getRelocationTable();
        boolean requireRelocation = relocations.getSize() > 0;
        Set<Address> targets = new TreeSet<>();
        for (MemoryBlock block : memory.getBlocks()) {
            String name = block.getName();
            if (!block.isInitialized() || !(".rdata".equals(name) || ".data".equals(name))) {
                continue;
            }
            Address start = block.getStart();
            long alignment = (-start.getOffset()) & 3L;
            for (long offset = alignment; offset <= block.getSize() - Integer.BYTES;
                    offset += Integer.BYTES) {
                monitor.checkCancelled();
                Address slot = start.add(offset);
                long value = Integer.toUnsignedLong(memory.getInt(slot, false));
                Address target = imageSpace.getAddress(value);
                if (!isCodeCandidate(target)) {
                    continue;
                }
                if (requireRelocation && !hasHighLow(relocations, slot)) {
                    continue;
                }
                targets.add(target);
            }
        }
        return targets;
    }

    private static boolean hasHighLow(RelocationTable relocations, Address address) {
        return relocations.getRelocations(address).stream().anyMatch(relocation ->
            relocation.getType() == BaseRelocation.IMAGE_REL_BASED_HIGHLOW);
    }

    // GOG: callbacks and array element constructors/destructors are passed with
    // PUSH imm32. Walk relocations even when the caller has not been analyzed.
    private void findCodePointers(Set<Address> targets) throws Exception {
        var installed = new TreeSet<Address>();
        var relocations = currentProgram.getRelocationTable();
        var memory = currentProgram.getMemory();
        var entries = relocations.getRelocations();
        while (entries.hasNext()) {
            monitor.checkCancelled();
            var relocation = entries.next();
            if (relocation.getType() != BaseRelocation.IMAGE_REL_BASED_HIGHLOW) {
                continue;
            }
            Address operand = relocation.getAddress();
            if (!isCodeCandidate(operand.previous())) {
                continue;
            }
            byte opcode = getByte(operand.previous());
            // C7 05 <slot> <entry> writes a function pointer at startup. Test
            // this before the one-byte opcodes: slot and entry are adjacent.
            boolean store = hasHighLow(relocations, operand.subtract(4))
                && getShort(operand.subtract(6)) == 0x05c7;
            if (!store && opcode != (byte) 0x68 && opcode != (byte) 0xb8) {
                continue;
            }
            var space = operand.getAddressSpace();
            Address handler = space.getAddress(Integer.toUnsignedLong(getInt(operand)));
            if (!isCodeCandidate(handler)) {
                continue;
            }
            if (store) {
                Address slot = space.getAddress(Integer.toUnsignedLong(getInt(operand.subtract(4))));
                MemoryBlock block = memory.getBlock(slot);
                if (block != null && ".data".equals(block.getName())) {
                    installed.add(handler);
                }
                continue;
            }
            if (opcode == (byte) 0x68) {
                if (!isUnwindContinuation(operand, handler)) {
                    targets.add(handler);
                }
                continue;
            }
            // MOV EAX,imm32 also loads data. Accept only the MSVC frame handler
            // thunk that loads FuncInfo and jumps to the shared routine.
            if (getByte(handler) != (byte) 0xb8
                    || !hasHighLow(relocations, handler.next()) || getByte(handler.add(5)) != (byte) 0xe9) {
                continue;
            }
            Address info = space.getAddress(Integer.toUnsignedLong(getInt(handler.next())));
            Address common = handler.add(10L + getInt(handler.add(6)));
            if (memory.contains(info) && getInt(info) == 0x19930520 && isCodeCandidate(common)) {
                targets.add(handler);
            }
        }
        // In Ngi32.dll a general routine can branch directly to the next
        // aligned-input variant. Both addresses have independent table slots.
        // Define the later entries first so Ghidra stops at their boundaries.
        for (Address entry : installed.descendingSet()) {
            monitor.checkCancelled();
            discoverFunction(entry);
        }
        targets.addAll(installed);
    }

    // In __global_unwind2 the target is the epilogue immediately after the
    // RtlUnwind call: PUSH resume / PUSH [EBP+8] / CALL rel32 / resume: POP ...
    private boolean isUnwindContinuation(Address operand, Address target) throws Exception {
        return target.equals(operand.add(12))
            && getInt(operand.add(4)) == 0xe80875ff
            && getLong(target) == 0xc35de58b5b5e5f5dL;
    }

    private boolean isCodeCandidate(Address address) {
        MemoryBlock block = currentProgram.getMemory().getBlock(address);
        // Joystick and World3D store DirectInput object arrays inside .text.
        // A relocated DWORD at byte zero is a pointer, not an x86 opcode.
        return block != null && ".text".equals(block.getName())
            && !hasHighLow(currentProgram.getRelocationTable(), address);
    }

    private Map<Address, Function> textFunctions() {
        Map<Address, Function> functions = new LinkedHashMap<>();
        for (Function function : currentProgram.getFunctionManager().getFunctions(true)) {
            Address entry = function.getEntryPoint();
            if (!function.isExternal() && isCodeCandidate(entry)) {
                functions.put(entry, function);
            }
        }
        return functions;
    }

    private void addAuditedEntries(Set<Address> targets) throws Exception {
        Address base = currentProgram.getImageBase();
        if (currentProgram.getName().equals("services.dll")) {
            // Four unreferenced groups between RET at 7b55 and the entry at 7e40.
            // Each has a lazy initializer, its matching release and a resource loader.
            for (int start : new int[] { 0x7b60, 0x7c10, 0x7cd0, 0x7d90 }) {
                targets.add(base.add(start));
                targets.add(base.add(start + 0x20));
                targets.add(base.add(start + 0x40));
            }
        }
        if (currentProgram.getName().equals("Behavior.dll")) {
            // Standalone routine after RET 8 and alignment, ending in RET 10h.
            // Its three atexit calls are invisible until the code is disassembled.
            targets.add(base.add(0x1e430));
        }
        if (currentProgram.getName().equals("iron3d.dll")) {
            // Both the exit callback at 112f0 and SEH cleanup thunks tail-jump
            // to the same destructor. Ghidra may absorb it into either caller.
            Address entry = base.add(0x12750);
            Function owner = getFunctionContaining(entry);
            if (owner != null && !owner.getEntryPoint().equals(entry)) {
                AddressSet destructor = new AddressSet(entry, base.add(0x12818));
                owner.setBody(owner.getBody().subtract(destructor));
            }
            targets.add(entry);
            discoverFunction(entry);
        }
    }

    private Map<Address, Function> discoverFunctions(Set<Address> targets,
            Map<Address, Function> before) throws Exception {
        while (true) {
            findExitCallbacks(before, targets);
            for (Address target : targets) {
                monitor.checkCancelled();
                discoverFunction(target);
            }
            analyzeChanges(currentProgram);
            monitor.checkCancelled();
            Map<Address, Function> after = textFunctions();
            if (before.keySet().containsAll(after.keySet())) {
                return after;
            }
            before = after;
        }
    }

    // GOG MSVC atexit wrappers: pass the argument to _onexit and convert its
    // pointer result to 0 or -1. Only the relative CALL displacement varies.
    private boolean isExitRegistration(Function function) throws Exception {
        Address entry = function.getEntryPoint();
        long size = function.getBody().getNumAddresses();
        if (size != 18 && size != 24) {
            return false;
        }
        String hex = HexFormat.of().formatHex(getBytes(entry, (int) size));
        return size == 18
            ? hex.startsWith("ff742404e8") && hex.endsWith("f7d81bc059f7d848c3")
            : hex.startsWith("558bec8b450850e8") && hex.endsWith("83c404f7d81bc0f7d8485dc3");
    }

    private void findExitCallbacks(Map<Address, Function> functions, Set<Address> targets)
            throws Exception {
        for (Function function : functions.values()) {
            monitor.checkCancelled();
            if (!isExitRegistration(function)) {
                continue;
            }
            for (var ref : getReferencesTo(function.getEntryPoint())) {
                if (ref.getReferenceType().isCall()) {
                    targets.add(exitCallback(ref.getFromAddress()));
                }
            }
        }
    }

    private Address exitCallback(Address call) throws Exception {
        // Initializers may finish writing globals between PUSH and CALL.
        // Stop at an unexpected instruction instead of guessing the argument.
        Address next = call;
        var relocations = currentProgram.getRelocationTable();
        while (true) {
            var instruction = getInstructionBefore(next);
            if (instruction == null || !next.equals(instruction.getMaxAddress().next())) {
                break;
            }
            next = instruction.getAddress();
            if (instruction.getLength() == 5 && getByte(next) == (byte) 0x68) {
                Address operand = next.next();
                long value = Integer.toUnsignedLong(getInt(operand));
                Address target = call.getAddressSpace().getAddress(value);
                if (isCodeCandidate(target)
                        && (relocations.getSize() == 0 || hasHighLow(relocations, operand))) {
                    return target;
                }
                break;
            }
            String op = instruction.getMnemonicString();
            boolean repDword = instruction.getLength() == 2 && getByte(next) == (byte) 0xf3
                && (getByte(next.next()) == (byte) 0xa5 || getByte(next.next()) == (byte) 0xab);
            if (!op.equals("MOV") && !op.equals("OR") && !op.equals("AND") && !op.equals("XOR")
                    && !repDword) {
                break;
            }
        }
        throw new IllegalStateException("Unresolved atexit argument at " + call + " near " + next);
    }

    private void discoverFunction(Address target) throws Exception {
        if (getFunctionAt(target) != null) {
            return;
        }
        Function owner = getFunctionContaining(target);
        if (owner != null && !splitAfterCall(owner, target)) {
            return;
        }
        Listing listing = currentProgram.getListing();
        if (listing.getUndefinedDataAt(target) != null) {
            disassemble(target);
        }
        if (listing.getInstructionAt(target) != null && getFunctionContaining(target) == null) {
            createFunction(target, null);
        }
    }

    // GOG: a non-returning call can make the next vtable or SEH entry look
    // like a continuation of the caller. Only split the audited patterns.
    private boolean splitAfterCall(Function owner, Address target) throws Exception {
        var call = getInstructionBefore(target);
        while (call != null && call.getMnemonicString().equals("NOP")) {
            call = getInstructionBefore(call.getAddress());
        }
        if (call == null || !owner.getBody().contains(call.getAddress())
                || call.getLength() != 5 || getByte(call.getAddress()) != (byte) 0xe8) {
            return false;
        }
        // Ghidra can model E8 00000000 as a push of the instruction pointer.
        Address dest = call.getMaxAddress().next().add(getInt(call.getAddress().next()));
        String module = currentProgram.getName();
        Address base = currentProgram.getImageBase();
        boolean throwCall = module.equals("Wizard.dll") && dest.equals(base.add(0x45c4));
        boolean exitCall = module.equals("iron_3d.exe") && dest.equals(base.add(0x170a))
            && target.equals(base.add(0x1555));
        boolean sehThunk = dest.equals(target) && target.equals(call.getMaxAddress().next())
            && getByte(target) == (byte) 0xe9;
        if (!throwCall && !exitCall && !sehThunk) {
            return false;
        }
        var body = owner.getBody();
        call.setFallThrough(null);
        owner.setBody(body.subtract(new AddressSet(call.getMaxAddress().next(), body.getMaxAddress())));
        return true;
    }

    private void writeLedger(Path output, Map<Address, Function> functions) throws IOException {
        StringBuilder tsv = new StringBuilder("rva\tsize\tname\tstatus\trust\n");
        for (Function function : functions.values()) {
            String name = function.getName();
            if (name.indexOf('\t') >= 0 || name.indexOf('\r') >= 0 || name.indexOf('\n') >= 0) {
                throw new IllegalStateException("Function name cannot be written to TSV at "
                    + function.getEntryPoint());
            }
            tsv.append(rva(function.getEntryPoint())).append('\t')
                .append(function.getBody().getNumAddresses()).append('\t')
                .append(name).append("\tnone\t-\n");
        }
        Files.createDirectories(output.toAbsolutePath().getParent());
        Files.writeString(output, tsv, StandardCharsets.UTF_8, StandardOpenOption.CREATE_NEW);
    }

    private void report(Path output, Set<Address> targets, Set<Address> originalEntries,
            Map<Address, Function> functions) {
        long added = functions.keySet().stream()
            .filter(entry -> !originalEntries.contains(entry)).count();
        int interior = 0;
        Set<Address> unresolved = new TreeSet<>();
        for (Address target : targets) {
            if (functions.containsKey(target)) {
                continue;
            }
            if (getFunctionContaining(target) != null) {
                interior++;
            } else {
                unresolved.add(target);
            }
        }
        println("Functions: " + functions.size() + ", added: " + added
            + ", interior targets: " + interior + ", unresolved targets: " + unresolved.size());
        for (Address target : unresolved) {
            println("Unresolved target: " + target + " (RVA " + rva(target) + ")");
        }
        println("Ledger: " + output.toAbsolutePath());
    }

    private String rva(Address address) {
        long offset = address.subtract(currentProgram.getImageBase());
        if (offset < 0 || offset > 0xffff_ffffL) {
            throw new IllegalStateException("Address is outside the PE32 RVA range: " + address);
        }
        return String.format(Locale.ROOT, "0x%08x", offset);
    }
}
