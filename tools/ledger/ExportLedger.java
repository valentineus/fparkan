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

import ghidra.app.plugin.core.analysis.AutoAnalysisManager;
import ghidra.app.script.GhidraScript;
import ghidra.app.util.bin.format.pe.BaseRelocation;
import ghidra.app.util.opinion.PeLoader;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressSet;
import ghidra.program.model.address.AddressSpace;
import ghidra.program.model.listing.Function;
import ghidra.program.model.listing.FlowOverride;
import ghidra.program.model.listing.Listing;
import ghidra.program.model.mem.Memory;
import ghidra.program.model.mem.MemoryBlock;
import ghidra.program.model.reloc.RelocationTable;
import ghidra.program.model.symbol.RefType;
import ghidra.program.model.symbol.Reference;
import ghidra.program.model.symbol.SourceType;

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
        Set<Address> aligned = new TreeSet<>();
        findRuntimeHelpers(aligned);
        addAuditedEntries(targets, aligned);
        Map<Address, Function> functions = discoverFunctions(targets, original);
        while (findAlignedFunctions(functions, aligned)) {
            targets.addAll(aligned);
            functions = discoverFunctions(targets, functions);
        }
        // iron3d 0x78c0 is itself discovered during the pointer scan.
        repairInterruptedBodies(aligned);
        for (Address entry : aligned) {
            checkAlignedBody(entry);
        }
        if (currentProgram.getName().equals("Behavior.dll")) {
            checkExpressionBodies();
            checkValueBodies();
        }
        if (currentProgram.getName().equals("ai.dll")) {
            repairAiMath();
        }

        Map<Address, Address> handlers = new LinkedHashMap<>();
        repairBranchTargets(handlers);
        switch (currentProgram.getName()) {
            case "ai.dll" -> recoverDivision(0x31af0, 0x5452e);
            case "Behavior.dll" -> recoverDivision(0x55340, 0x6659e);
            case "Control.dll" -> recoverDivision(0x37d10, 0x413fe);
            case "Effect.dll" -> recoverDivision(0x19ab0, 0x22b1e);
        }
        functions = textFunctions();
        checkBranches(functions, handlers);
        Path output = directory.resolve(currentProgram.getName() + ".tsv");
        writeLedger(output, functions);
        report(output, targets, original.keySet(), functions);
    }

    // The four copies have identical layout. Unlike a vtable the unaligned
    // array contains labels in one function, including 16 INT 6 paths.
    private void recoverDivision(int coreRva, int tableRva) throws Exception {
        Address base = currentProgram.getImageBase();
        Address core = base.add(coreRva);
        Address table = base.add(tableRva);
        Address jump = core.add(0x11d);
        checkEaxSwitch(coreRva + 0x11d, tableRva, 64);
        if (!HexFormat.of().formatHex(getBytes(core.add(0x117), 6)).equals("83ec2c83e03f")) {
            throw new IllegalStateException("Unexpected division selector at " + jump);
        }
        // The remainder helpers follow the last register pair. Both have
        // their own stack wrapper and a separate CALL/RET entry point.
        int[] offsets = {0, 0x117, 0x5b6, 0x5c9, 0x5dc, 0x628, 0x674, 0x6a8,
            0x6dc, 0x728, 0x774, 0x7a8, 0x7dc, 0x7f1,
            0x806, 0xa0c, 0xabe, 0xcc4, 0xd79, 0xd7f, 0xd85, 0xd88, 0xd8b};
        Address end = core.add(offsets[offsets.length - 1]);
        if (!HexFormat.of().formatHex(getBytes(core.add(0xd85), 6)).equals("d9f3c3d9f2c3")) {
            throw new IllegalStateException("Missing FPATAN/FPTAN entries before " + end);
        }
        for (Address pc = core; pc.compareTo(end) < 0;) {
            if (getInstructionAt(pc) == null) {
                disassemble(pc);
            }
            var ins = getInstructionAt(pc);
            if (ins == null || ins.getMaxAddress().compareTo(end) >= 0) {
                throw new IllegalStateException("Incomplete division code at " + pc);
            }
            pc = ins.getMaxAddress().next();
        }
        Address next = core.add(0x5b6);
        for (int i = 63; i >= 0; --i) {
            Address target = toAddr(Integer.toUnsignedLong(getInt(table.add(4 * i))));
            boolean trap = (i & 7) == 1 || (i & 7) == 3;
            if (target.compareTo(next) >= 0 || getInstructionAt(target) == null
                    || (trap ? getShort(next.subtract(2)) != 0x06cd : getByte(next.previous()) != (byte) 0xc3)) {
                throw new IllegalStateException("Unexpected division case " + i + " at " + target);
            }
            currentProgram.getReferenceManager().addMemoryReference(jump, target,
                RefType.COMPUTED_JUMP, SourceType.ANALYSIS, Reference.MNEMONIC);
            next = target;
        }
        if (!next.equals(jump.add(7))) {
            throw new IllegalStateException("Missing first division case at " + next);
        }
        for (int i = 0; i + 1 < offsets.length; ++i) {
            Address start = core.add(offsets[i]);
            AddressSet body = new AddressSet(start, core.add(offsets[i + 1] - 1));
            if (offsets[i] >= 0x806) {
                if (getInstructionAt(start) == null || getByte(body.getMaxAddress()) != (byte) 0xc3) {
                    throw new IllegalStateException("Invalid x87 helper boundaries at " + start);
                }
                var instructions = currentProgram.getListing().getInstructions(body, true);
                while (instructions.hasNext()) {
                    var ins = instructions.next();
                    if (ins.getFlowType().isJump()) {
                        for (Address dst : ins.getFlows()) {
                            if (!body.contains(dst)) {
                                throw new IllegalStateException("Jump leaves x87 helper at " + ins.getAddress());
                            }
                        }
                    }
                }
            }
            Function f = getFunctionAt(start);
            if (f == null) {
                currentProgram.getFunctionManager().createFunction(null, start, body, SourceType.ANALYSIS);
            } else {
                f.setBody(body);
            }
        }
        analyzeChanges(currentProgram);
        for (int i = 0; i + 1 < offsets.length; ++i) {
            Address start = core.add(offsets[i]);
            checkAlignedBody(start);
            if (!getFunctionAt(start).getBody().hasSameAddresses(
                    new AddressSet(start, core.add(offsets[i + 1] - 1)))) {
                throw new IllegalStateException("Changed division body at " + start);
            }
        }
    }

    private void repairInterruptedBodies(Set<Address> aligned) throws Exception {
        switch (currentProgram.getName()) {
            case "MisLoad.dll" -> {
                repairInitializer(0x5d10, 0x11258, 0xe28c, 0x4a20, aligned);
                repairInitializer(0x6640, 0x114c8, 0xe28c, 0x4a20, aligned);
            }
            case "Wizard.dll" -> repairInitializer(0x13d0, 0x10380, 0xc15c, 0x13f0, aligned);
            case "iron3d.dll" -> {
                // An operand reference to 0x8080 splits MOV [ESP+1ch],21h.
                Address base = currentProgram.getImageBase();
                Address gap = base.add(0x807e);
                if (!HexFormat.of().formatHex(getBytes(gap, 13)).equals("c744241c21000000e855c80300")
                        || (getInt(base.add(0x8c4c)) & 0xffffff) != 0x10c2) {
                    throw new IllegalStateException("Unexpected iron3d dispatch at " + gap);
                }
                checkEaxSwitch(0x8ae4, 0x8c50, 4);
                restoreBody(base.add(0x78c0), gap, 8, base.add(0x8c4e), aligned);
            }
        }
    }

    // The address and immediate in the second MOV were marked as a table
    // of two pointers. The actual vtable is in .rdata.
    private void repairInitializer(int rva, int object, int table, int method,
            Set<Address> aligned) throws Exception {
        Address base = currentProgram.getImageBase();
        Address entry = base.add(rva);
        Address slot = base.add(table);
        var relocs = currentProgram.getRelocationTable();
        if (getShort(entry) != 0x05c7 || getInt(entry.add(6)) != 0
                || getShort(entry.add(10)) != 0x05c7 || getByte(entry.add(20)) != (byte) 0xc3
                || !hasHighLow(relocs, slot) || getInt(slot) != (int) base.add(method).getOffset()) {
            throw new IllegalStateException("Unexpected initializer at " + entry);
        }
        for (int[] pair : new int[][] {{2, object + 4}, {12, object}, {16, table}}) {
            Address field = entry.add(pair[0]);
            if (!hasHighLow(relocs, field) || getInt(field) != (int) base.add(pair[1]).getOffset()) {
                throw new IllegalStateException("Unexpected initializer operand at " + field);
            }
        }
        restoreBody(entry, entry.add(10), 10, entry.add(20), aligned);
    }

    private void restoreBody(Address entry, Address gap, int length, Address end,
            Set<Address> aligned) throws Exception {
        Function f = getFunctionAt(entry);
        var prev = getInstructionBefore(gap);
        if (f == null || prev == null || !gap.equals(prev.getFallThrough())
                || !f.getBody().contains(prev.getAddress())) {
            throw new IllegalStateException("No continuation into " + gap);
        }
        if (getInstructionAt(gap) == null) {
            clearListing(gap.add(2), gap.add(length - 1));
            disassemble(gap);
        }
        var instruction = getInstructionAt(gap);
        if (instruction == null || instruction.getLength() != length) {
            throw new IllegalStateException("Cannot restore instruction at " + gap);
        }
        f.setBody(new AddressSet(entry, end));
        aligned.add(entry);
    }

    private void repairBranchTargets(Map<Address, Address> handlers) throws Exception {
        Address base = currentProgram.getImageBase();
        switch (currentProgram.getName()) {
            case "ai.dll" -> repairAiBranches(handlers);
            case "Behavior.dll" -> {
                // __math_exit, also a separate tail in ai.dll (0x23d2b).
                Address exit = base.add(0x508ab);
                requireJump(base.add(0x4d030), exit);
                if (getFunctionAt(exit) == null) {
                    currentProgram.getFunctionManager().createFunction(null, exit,
                        new AddressSet(exit, base.add(0x508d4)), SourceType.ANALYSIS);
                }
                if (!getFunctionAt(exit).getBody().hasSameAddresses(new AddressSet(exit, base.add(0x508d4)))) {
                    throw new IllegalStateException("Unexpected math exit at " + exit);
                }
                repairExponent(0x519ee, 0x506d6);
            }
            case "Control.dll" -> repairExponent(0x3506e, 0x343b6);
            case "Effect.dll" -> repairExponent(0x1613e, 0x162f6);
        }
    }

    private void repairAiBranches(Map<Address, Address> handlers) throws Exception {
        Address base = currentProgram.getImageBase();
        // Shared Return Calls reclassifies two JMPs to MOV EAX,[EBP-28h]
        // when the changed bodies are analyzed. Drain that work here.
        String option = "Shared Return Calls";
        String previous = getCurrentAnalysisOptionsAndValues(currentProgram).get(option);
        var analysis = AutoAnalysisManager.getAnalysisManager(currentProgram);
        setAnalysisOption(currentProgram, option, "false");
        try {
            analysis.initializeOptions();
            Address value = base.add(0x31a7a);
            for (int rva : new int[] {0x31996, 0x31a48}) {
                requireJump(base.add(rva), value);
                getInstructionAt(base.add(rva)).setFlowOverride(FlowOverride.NONE);
            }
            if (getFunctionAt(value) != null) {
                removeFunction(getFunctionAt(value));
            }
            repairSeh(base.add(0x2fde0), 0x357f0, 0x2fe9c, 0x2ff86, handlers, 0x2ff24);
            repairSeh(base.add(0x31790), 0x35820, 0x31862, 0x31a7f, handlers, 0x318d6, 0x319cc);
            repairExponent(0x2b63e, 0x23b56);
            analyzeChanges(currentProgram);
            if (getFunctionAt(value) != null || !getFunctionAt(base.add(0x31790)).getBody().contains(value)) {
                throw new IllegalStateException("Split ai SEH continuation at " + value);
            }
        } finally {
            setAnalysisOption(currentProgram, option, previous);
            analysis.initializeOptions();
        }
    }

    private void requireJump(Address source, Address target) {
        var jump = getInstructionAt(source);
        if (jump == null || !jump.getMnemonicString().startsWith("J") || jump.getDefaultFlows().length != 1
                || !jump.getDefaultFlows()[0].equals(target)) {
            throw new IllegalStateException("Unexpected jump at " + source + " to " + target);
        }
    }

    private void repairExponent(int rva, int zero) throws Exception {
        Address base = currentProgram.getImageBase();
        Address entry = base.add(rva);
        Address overflow = entry.subtract(0x4e);
        requireJump(entry.add(0x1b), overflow);
        requireJump(overflow.add(0x2a), base.add(zero));
        AddressSet body = new AddressSet(entry, entry.add(0x42));
        body.addRange(overflow, overflow.add(0x2e));
        getFunctionAt(entry).setBody(body);
    }

    // A scope table points at a six-byte filter and a 17-byte handler.
    // The normal path jumps over both and owns the shared continuation.
    private void repairSeh(Address entry, int table, int branch, int zero,
            Map<Address, Address> handlers, int... filters) throws Exception {
        Address base = currentProgram.getImageBase();
        Address slot = base.add(table);
        if (getInt(entry.add(6)) != (int) slot.getOffset()
                || getInt(entry.add(11)) != (int) base.add(0x2f2e0).getOffset()) {
            throw new IllegalStateException("Unexpected SEH prologue at " + entry);
        }
        requireJump(base.add(branch), base.add(zero));
        AddressSet body = new AddressSet(entry, base.add(zero + 21));
        for (int rva : filters) {
            Address filter = base.add(rva);
            Address handler = filter.add(6);
            Address resume = handler.add(17);
            if (getInt(slot) != -1 || getInt(slot.add(4)) != (int) filter.getOffset()
                    || getInt(slot.add(8)) != (int) handler.getOffset()
                    || !HexFormat.of().formatHex(getBytes(filter, 9)).equals("b801000000c38b65e8")) {
                throw new IllegalStateException("Unexpected SEH record at " + slot);
            }
            requireJump(filter.subtract(2), resume);
            getFunctionAt(handler).setBody(new AddressSet(handler, resume.previous()));
            body.deleteRange(filter, resume.previous());
            handlers.put(handler, entry);
            slot = slot.add(12);
        }
        getFunctionAt(entry).setBody(body);
    }

    private void checkBranches(Map<Address, Function> functions, Map<Address, Address> handlers)
            throws Exception {
        var text = currentProgram.getMemory().getBlock(".text");
        for (Function f : functions.values()) {
            monitor.checkCancelled();
            var body = f.getBody();
            long bytes = 0;
            var instructions = currentProgram.getListing().getInstructions(body, true);
            while (instructions.hasNext()) {
                var ins = instructions.next();
                bytes += ins.getLength();
                // Include JMPs that the analyzer models as tail calls.
                if (ins.getMnemonicString().startsWith("J") || ins.getFlowType().isJump()) {
                    for (Address target : ins.getDefaultFlows()) {
                        if (text.contains(target) && (getInstructionAt(target) == null
                                || (!body.contains(target) && getFunctionContaining(target) == null))) {
                            throw new IllegalStateException("Unresolved jump at " + ins.getAddress()
                                + " to " + target);
                        }
                    }
                }
            }
            if (bytes != body.getNumAddresses()) {
                throw new IllegalStateException("Incomplete instruction coverage at " + f.getEntryPoint());
            }
            for (var span : body.getAddressRanges()) {
                var last = getInstructionContaining(span.getMaxAddress());
                if (last == null) {
                    throw new IllegalStateException("Missing final instruction at " + span);
                }
                Address next = last.getFallThrough();
                if (next == null || body.contains(next)) {
                    continue;
                }
                Address owner = handlers.get(f.getEntryPoint());
                if (owner != null && functions.get(owner).getBody().contains(next)) {
                    continue;
                }
                // A CRT adapter can fall through to an independently called entry.
                boolean called = false;
                for (var ref : getReferencesTo(next)) {
                    if (ref.getReferenceType().isCall() && !body.contains(ref.getFromAddress())) {
                        called = true;
                        break;
                    }
                }
                if (!called || !functions.containsKey(next)) {
                    throw new IllegalStateException("Unresolved fall-through at " + last.getAddress());
                }
            }
        }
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
        if (currentProgram.getName().equals("Ngi32.dll")) {
            findDispatchStores(installed);
        }
        for (Address entry : installed.descendingSet()) {
            monitor.checkCancelled();
            discoverFunction(entry);
        }
        targets.addAll(installed);
    }

    // Ngi32.dll 0x2f90 also copies an immediate through EAX, ECX or EDX.
    // Follow each load to its first store. A pointer may stay live across
    // many unrelated writes, e.g. EDX from 0x2fdf to 0x308f.
    private void findDispatchStores(Set<Address> installed) throws Exception {
        Address base = currentProgram.getImageBase();
        var relocations = currentProgram.getRelocationTable();
        var pending = new LinkedHashMap<String, Address>();
        Address pc = base.add(0x2f90);
        while (pc.compareTo(base.add(0x4162)) < 0) {
            monitor.checkCancelled();
            var ins = getInstructionAt(pc);
            if (ins == null) {
                throw new IllegalStateException("Missing dispatch instruction at " + pc);
            }
            // The ECX load before JE 0x3da2 reaches a store on fall-through.
            if (!pending.isEmpty() && ins.getFlowType().isJump() && !pc.equals(base.add(0x3863))) {
                throw new IllegalStateException("Check dispatch control flow at " + pc);
            }
            for (Object result : ins.getResultObjects()) {
                if (result instanceof ghidra.program.model.lang.Register reg
                        && pending.containsKey(reg.getName())) {
                    throw new IllegalStateException("Dispatch register overwritten at " + pc);
                }
            }
            if (ins.getMnemonicString().equals("MOV")) {
                int op = Byte.toUnsignedInt(getByte(pc));
                if (op >= 0xb8 && op <= 0xba && hasHighLow(relocations, pc.next())) {
                    Address value = pc.getAddressSpace().getAddress(Integer.toUnsignedLong(getInt(pc.next())));
                    if (isCodeCandidate(value)) {
                        pending.put(ins.getRegister(0).getName(), value);
                    }
                } else if (op == 0xa3 || (op == 0x89 && (getByte(pc.next()) & 0xc7) == 0x05)) {
                    Address operand = pc.add(op == 0xa3 ? 1 : 2);
                    long slot = Integer.toUnsignedLong(getInt(operand)) - base.getOffset();
                    if (slot >= 0x3a058 && slot <= 0x3a368 && hasHighLow(relocations, operand)) {
                        Address value = pending.remove(ins.getRegister(1).getName());
                        if (value != null) {
                            installed.add(value);
                        }
                    }
                }
            }
            pc = ins.getMaxAddress().next();
        }
        if (!pending.isEmpty()) {
            throw new IllegalStateException("Missing dispatch stores for " + pending);
        }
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

    // The GOG modules link the same MSVC routines with and without callers.
    // Match whole position-independent bodies, including all return paths.
    private void findRuntimeHelpers(Set<Address> aligned) throws Exception {
        Memory memory = currentProgram.getMemory();
        MemoryBlock text = memory.getBlock(".text");
        for (String hex : new String[] {
                // __allmul (Terrain.dll 0x5e840)
                "8b4424088b4c24100bc88b4c240c75098b442404f7e1c21000"
                    + "53f7e18bd88b442408f764241403d88b442408f7e103d35bc21000",
                // __allshl (Terrain.dll 0x603c0)
                "80f940731580f92073060fa5c2d3e0c38bd033c080e11fd3e2c333c033d2c3",
                // ST(0) -> 2^ST(0) (Behavior.dll 0x50800)
                "d9c0d9fcdce1d9c9d9e0d9f0d9e8dec1d9fdddd9c3",
                // memcmp (services.dll 0x30a30)
                "8b44240c85c074448b54240456578bf28b7c24100bd783e2037432a901000000740b8a0e"
                    + "3a0f7552464748741d8a0e8a1738d175458a4e018a570138d1753b83c70283c60283e802"
                    + "75e35f5ec38bc883e003c1e902742bf3a774278b4efc8b57fc38d1751038f5750cc1e910"
                    + "c1ea1038d1750238f5b8000000001bc05f83d8ff5ec385c074c48b168b0f38ca75e74874"
                    + "1838ee75e048741181e10000ff0081e20000ff003bd175cd485f5ec3",
                // strcmp (services.dll 0x14100)
                "8b5424048b4c2408f7c203000000753c8b023a01752e0ac074263a610175250ae4741dc1"
                    + "e8103a410275190ac074113a6103751083c10483c2040ae475d28bff33c0c3901bc0d1e0"
                    + "40c38bfff7c20100000074148a02423a0175e9410ac074e0f7c20200000074a8668b0283"
                    + "c2023a0175d20ac074ca3a610175c90ae474c183c102eb8c",
                // strncmp (services.dll 0x17330)
                "558bec5756538b4d10e3268bd98b7d088bf733c0f2aef7d903cb8bfe8b750cf3a68a46ff"
                    + "33c93a47ff770474044949f7d18bc15b5e5fc9c3"}) {
            byte[] body = HexFormat.of().parseHex(hex);
            Address cursor = text.getStart();
            while (cursor.compareTo(text.getEnd()) <= 0) {
                Address entry = memory.findBytes(cursor, text.getEnd(), body, null, true, monitor);
                if (entry == null) {
                    break;
                }
                if (entry.getOffset() % 16 != 0 || !isCodeCandidate(entry)) {
                    throw new IllegalStateException("Unexpected runtime helper at " + entry);
                }
                aligned.add(entry);
                cursor = entry.add(body.length);
            }
        }
    }

    // Eight-way switches put relocated data after the RETs, breaking the
    // aligned runs of projection and screen-ray methods in all three DLLs.
    private void checkCameraSwitch(int rva, int tableRva) throws Exception {
        checkEaxSwitch(rva, tableRva, 8);
    }

    private void checkEaxSwitch(int rva, int tableRva, int count) throws Exception {
        Address base = currentProgram.getImageBase();
        Address jump = base.add(rva);
        Address table = base.add(tableRva);
        var relocations = currentProgram.getRelocationTable();
        if ((getInt(jump) & 0xffffff) != 0x8524ff
                || getInt(jump.add(3)) != (int) table.getOffset()
                || !hasHighLow(relocations, jump.add(3))) {
            throw new IllegalStateException("Unexpected indexed jump at " + jump);
        }
        for (int i = 0; i < count; ++i) {
            Address slot = table.add(4 * i);
            long target = Integer.toUnsignedLong(getInt(slot));
            if (!hasHighLow(relocations, slot) || target < jump.getOffset() + 7
                    || target >= table.getOffset()) {
                throw new IllegalStateException("Unexpected switch case at " + slot);
            }
        }
    }

    // MSVC exposes a register entry, a stack entry and a common kernel.
    // CALL_RETURN on __fload_withFB hides the continuation of the stack entry.
    private void repairAiMath() throws Exception {
        Address base = currentProgram.getImageBase();
        Address loader = base.add(0x23cc5);
        Function load = getFunctionAt(loader);
        if (load == null || !load.getName().equals("__fload_withFB")
                || getByte(base.add(0x23cd6)) != (byte) 0xc3
                || getByte(base.add(0x23d07)) != (byte) 0xc3) {
            throw new IllegalStateException("Unexpected ai x87 loader");
        }
        // The heuristic sees several calls followed immediately by another
        // entry. Do not let it delete the recovered instructions again.
        String option = "Non-Returning Functions - Discovered";
        String previous = getCurrentAnalysisOptionsAndValues(currentProgram).get(option);
        var analysis = AutoAnalysisManager.getAnalysisManager(currentProgram);
        setAnalysisOption(currentProgram, option, "false");
        try {
            analysis.initializeOptions();
            load.setNoReturn(false);
            // Release the shared epilogue from the acos kernel first.
            getFunctionAt(base.add(0x2160d)).setBody(
                new AddressSet(base.add(0x2160d), base.add(0x216ba)));
            int[] calls = {0x1db98, 0x1dc88, 0x1dd38, 0x1dee8, 0x2104d, 0x2107c,
                0x210ed, 0x2112a, 0x21608};
            for (int rva : calls) {
                Address pc = base.add(rva);
                if (getByte(pc) != (byte) 0xe8 || !pc.add(5 + getInt(pc.next())).equals(loader)) {
                    throw new IllegalStateException("Unexpected ai x87 call at " + pc);
                }
                if (getInstructionAt(pc) != null) {
                    getInstructionAt(pc).setFlowOverride(FlowOverride.NONE);
                }
            }
            // Divide at direct call targets, including 1db9d and 21052.
            // The two stack adapters fall through to those same kernels.
            int[][] spans = {{0x1db80, 0x1db93}, {0x1db94, 0x1db9c}, {0x1db9d, 0x1dc39},
                {0x21049, 0x21051}, {0x21052, 0x21224}, {0x21225, 0x2124c},
                {0x21604, 0x2160c}, {0x2160d, 0x216ba}, {0x23d1e, 0x23d2a},
                {0x23d55, 0x23d68}, {0x23d69, 0x23e0b}};
            for (int[] span : spans) {
                Address start = base.add(span[0]);
                Address end = base.add(span[1]);
                AddressSet body = new AddressSet(start, end);
                for (Address pc = start; pc.compareTo(end) <= 0;) {
                    if (getInstructionAt(pc) == null) {
                        disassemble(pc);
                    }
                    var ins = getInstructionAt(pc);
                    if (ins == null || !body.contains(ins.getMaxAddress())) {
                        throw new IllegalStateException("Incomplete ai x87 instruction at " + pc);
                    }
                    pc = ins.getMaxAddress().next();
                }
                Function f = getFunctionAt(start);
                if (f == null) {
                    currentProgram.getFunctionManager().createFunction(null, start, body, SourceType.ANALYSIS);
                } else {
                    f.setBody(body);
                }
            }
            analyzeChanges(currentProgram);
            for (int rva : calls) {
                Address pc = base.add(rva);
                if (!pc.add(5).equals(getInstructionAt(pc).getFallThrough()) || load.hasNoReturn()) {
                    throw new IllegalStateException("Lost ai x87 return at " + pc);
                }
            }
            for (int[] span : spans) {
                Address start = base.add(span[0]);
                var expected = new AddressSet(start, base.add(span[1]));
                if (!getFunctionAt(start).getBody().hasSameAddresses(expected)) {
                    throw new IllegalStateException("Changed ai x87 body at " + start);
                }
            }
        } finally {
            setAnalysisOption(currentProgram, option, previous);
            analysis.initializeOptions();
        }
    }

    private void checkExpressionBodies() throws Exception {
        Address base = currentProgram.getImageBase();
        // Parser, postfix evaluator and scanner. The 16 pointers after RET 8
        // are local branch targets, including the out-of-order unary minus.
        for (int[] span : new int[][] {{0x47460, 0x47d22}, {0x47d30, 0x481fa},
                {0x48240, 0x48390}}) {
            Function f = getFunctionAt(base.add(span[0]));
            if (f == null || !f.getBody().hasSameAddresses(
                    new AddressSet(base.add(span[0]), base.add(span[1])))) {
                throw new IllegalStateException("Unexpected expression body at " + base.add(span[0]));
            }
        }
        Address jump = base.add(0x47ea4);
        Address table = base.add(0x481fc);
        var relocations = currentProgram.getRelocationTable();
        if (!HexFormat.of().formatHex(getBytes(jump.subtract(9), 12))
                    .equals("83f90f0f8764020000ff248d")
                || getInt(jump.add(3)) != (int) table.getOffset()
                || !hasHighLow(relocations, jump.add(3))
                || !isPadding(table.previous(), table)
                || !isPadding(table.add(64), base.add(0x48240))) {
            throw new IllegalStateException("Unexpected expression switch at " + jump);
        }
        Function evaluator = getFunctionAt(base.add(0x47d30));
        for (int i = 0; i < 16; ++i) {
            Address slot = table.add(4 * i);
            Address target = base.getAddressSpace().getAddress(Integer.toUnsignedLong(getInt(slot)));
            if (!hasHighLow(relocations, slot) || getFunctionContaining(slot) != null
                    || !evaluator.getBody().contains(target) || getInstructionAt(target) == null) {
                throw new IllegalStateException("Unexpected expression case at " + slot);
            }
        }
    }

    // Entry, indexed JMP, six local destinations. Types 0 and 4 share a case.
    private static final int[][] VALUE_SWITCHES = {
        {0x45be0, 0x45bed, 0x45cf4}, {0x45d10, 0x45d1b, 0x45d98},
        {0x45db0, 0x45db8, 0x45e14}, {0x45e30, 0x45e39, 0x45ebc},
        {0x45ee0, 0x45ee8, 0x45f48}, {0x45f60, 0x45f6f, 0x4602c},
        {0x46050, 0x46066, 0x4617c}, {0x461a0, 0x461b6, 0x4629c},
        {0x462c0, 0x462d3, 0x463fc}, {0x46420, 0x46436, 0x4652c},
        {0x465d0, 0x465de, 0x4663c}, {0x46660, 0x4666e, 0x466cc},
        {0x466f0, 0x466fb, 0x46744}, {0x46760, 0x4676b, 0x467b4},
        {0x467d0, 0x467db, 0x46814}, {0x46830, 0x4683b, 0x46874},
        {0x46890, 0x46898, 0x468bc}, {0x468e0, 0x468e8, 0x4690c},
        {0x46930, 0x4693c, 0x46994}, {0x469b0, 0x469bb, 0x469f8}
    };

    // First wrapper, number of fields, method called with the selected field.
    private static final int[][] VALUE_WRAPPERS = {
        {0x46550, 4, 0x45be0}, {0x46a10, 4, 0x45f60}, {0x46a90, 4, 0x46050},
        {0x46b10, 4, 0x461a0}, {0x46b90, 1, 0x462c0}, {0x46bb0, 1, 0x46420}
    };

    private void checkValueBodies() throws Exception {
        Address base = currentProgram.getImageBase();
        var relocations = currentProgram.getRelocationTable();
        for (int[] row : VALUE_SWITCHES) {
            Function f = getFunctionAt(base.add(row[0]));
            Address jump = base.add(row[1]);
            Address table = base.add(row[2]);
            int opcode = getInt(jump) & 0xffffff;
            if (f == null || (opcode != 0x8524ff && opcode != 0x9524ff)
                    || !f.getBody().contains(jump) || !hasHighLow(relocations, jump.add(3))
                    || getInt(jump.add(3)) != (int) table.getOffset()
                    || getInt(table) != getInt(table.add(16))
                    || !isPadding(f.getBody().getMaxAddress().next(), table)
                    || !isPadding(table.add(24), base.add((row[2] + 24 + 15) & ~15))) {
                throw new IllegalStateException("Unexpected value switch at " + jump);
            }
            for (int i = 0; i < 6; ++i) {
                Address slot = table.add(4 * i);
                Address dest = base.getAddressSpace().getAddress(Integer.toUnsignedLong(getInt(slot)));
                if (!hasHighLow(relocations, slot) || getFunctionContaining(slot) != null
                        || !f.getBody().contains(dest) || getInstructionAt(dest) == null) {
                    throw new IllegalStateException("Unexpected value case at " + slot);
                }
            }
        }
        String[] fields = {"8b512850", "8b512c50", "508d5130", "508d5134"};
        for (int[] row : VALUE_WRAPPERS) {
            for (int i = 0; i < row[1]; ++i) {
                Address entry = base.add(row[0] + 32 * i);
                Function f = getFunctionAt(entry);
                if (f == null || !f.getBody().hasSameAddresses(new AddressSet(entry, entry.add(16)))
                        || !HexFormat.of().formatHex(getBytes(entry, 10))
                            .equals("8b442404" + fields[i] + "52e8")
                        || !entry.add(14L + getInt(entry.add(10))).equals(base.add(row[2]))
                        || (getInt(entry.add(14)) & 0xffffff) != 0x04c2
                        || !isPadding(entry.add(17), entry.add(32))) {
                    throw new IllegalStateException("Unexpected value wrapper at " + entry);
                }
            }
        }
    }

    private void addAuditedEntries(Set<Address> targets, Set<Address> aligned) throws Exception {
        Address base = currentProgram.getImageBase();
        if (currentProgram.getName().equals("ai.dll")) {
            Address entry = base.add(0x4510);
            Address slot = base.add(0x343fc);
            if (!HexFormat.of().formatHex(getBytes(entry, 9)).equals("8b410c83c10cff6004")
                    || !hasHighLow(currentProgram.getRelocationTable(), slot)
                    || getInt(slot) != (int) base.add(0x6d60).getOffset()) {
                throw new IllegalStateException("Unexpected embedded list dispatch");
            }
            aligned.add(entry);
        }
        if (currentProgram.getName().equals("Behavior.dll")) {
            for (int[] row : VALUE_SWITCHES) {
                aligned.add(base.add(row[0]));
            }
            for (int[] row : VALUE_WRAPPERS) {
                for (int i = 0; i < row[1]; ++i) {
                    aligned.add(base.add(row[0] + 32 * i));
                }
            }
            // Tail calls to timer and string methods on embedded objects.
            for (int[] thunk : new int[][] {{0x2ccb0, 0x58, 0x4c550}, {0x47430, 0, 0x48ca0},
                    {0x47440, 12, 0x48ca0}, {0x47450, 24, 0x48ca0}}) {
                Address entry = base.add(thunk[0]);
                Address jump = entry.add(thunk[1] == 0 ? 0 : 3);
                if ((thunk[1] != 0 && (getInt(entry) & 0xffffff) != (0xc183 | thunk[1] << 16))
                        || (getByte(jump) & 0xff) != 0xe9
                        || !jump.add(5L + getInt(jump.next())).equals(base.add(thunk[2]))
                        || !isPadding(jump.add(5), entry.add(16))) {
                    throw new IllegalStateException("Unexpected member thunk at " + entry);
                }
                aligned.add(entry);
            }
        }
        if (currentProgram.getName().equals("ArealMap.dll")) {
            // Six-way branches precede both runs containing throws. The last
            // table ends immediately before the next aligned entry at 1b4e0.
            checkEaxSwitch(0x1a78a, 0x1a90c, 6);
            checkEaxSwitch(0x1b18f, 0x1b4b0, 6);
            checkEaxSwitch(0x1b230, 0x1b4c8, 6);
            for (int rva : new int[] {0x1a930, 0x1a9a0, 0x1aa10, 0x1aa70, 0x1ad80,
                    0x1b4e0, 0x1ba70}) {
                aligned.add(base.add(rva));
            }
            // Two XY normalizers call g_FastProc + 0x2c. The third routine
            // ends with a tail jump to +0x34 after its three component tests.
            for (int rva : new int[] {0x177fa, 0x17867, 0x178df}) {
                Address operand = base.add(rva);
                if (getInt(operand) != (int) base.add(0x390e8).getOffset()
                        || !hasHighLow(currentProgram.getRelocationTable(), operand)) {
                    throw new IllegalStateException("Unexpected g_FastProc import at " + operand);
                }
            }
            if ((getInt(base.add(0x17806)) & 0xffffff) != 0x2c50ff
                    || (getInt(base.add(0x17873)) & 0xffffff) != 0x2c50ff
                    || (getInt(base.add(0x178e3)) & 0xffffff) != 0x3460ff) {
                throw new IllegalStateException("Unexpected ArealMap normalization dispatch");
            }
            for (int rva : new int[] {0x177d0, 0x17840, 0x178a0}) {
                aligned.add(base.add(rva));
            }
        }
        if (currentProgram.getName().equals("Terrain.dll")) {
            // Dead epilogues (RET 4 and RET 0xc) remain after unconditional throws.
            if (!endsWithThrow(base.add(0x50b44)) || !endsWithThrow(base.add(0x50b84))
                    || (getInt(base.add(0x50b51)) & 0xffffff) != 0x04c2
                    || (getInt(base.add(0x50b8b)) & 0xffffff) != 0x0cc2) {
                throw new IllegalStateException("Unexpected Terrain throw epilogue");
            }
            for (int rva : new int[] {0x50b60, 0x50b90, 0x50c00, 0x50ce0, 0x50da0, 0x50e40,
                    0x50e70, 0x50f90}) {
                aligned.add(base.add(rva));
            }
            checkCameraSwitch(0x55f9d, 0x56030);
            checkCameraSwitch(0x56259, 0x56388);
            checkCameraSwitch(0x56485, 0x564c0);
            for (int rva : new int[] {0x55f40, 0x55f80, 0x56240, 0x563b0, 0x56410, 0x56460}) {
                aligned.add(base.add(rva));
            }
        }
        if (currentProgram.getName().equals("Ngi32.dll")) {
            // NRes sorter: cases 1..11 store the comparator in the stack slot
            // later used by CALL [ESP+0x14]. Case 0 disables sorting.
            var relocations = currentProgram.getRelocationTable();
            for (int mode = 1; mode <= 11; ++mode) {
                Address slot = base.add(0x12660 + 4 * mode);
                Address arm = base.getAddressSpace().getAddress(Integer.toUnsignedLong(getInt(slot)));
                if (!hasHighLow(relocations, slot) || getInt(arm) != 0x142444c7
                        || !hasHighLow(relocations, arm.add(4)) || getInt(base.add(0x1262f)) != 0x142454ff) {
                    throw new IllegalStateException("Unexpected NRes comparator for mode " + mode);
                }
                targets.add(base.getAddressSpace().getAddress(Integer.toUnsignedLong(getInt(arm.add(4)))));
            }
        }
        if (currentProgram.getName().equals("Behavior.dll")) {
            aligned.add(base.add(0x47d30));
            // The two 19-byte methods adjust ECX to different embedded curves
            // and transfer the original stack argument to the same evaluator.
            for (int rva : new int[] {0x1f660, 0x1f8a0}) {
                Address pc = base.add(rva);
                if ((getShort(pc.add(4)) & 0xffff) != 0xc181
                        || getInt(pc.add(6)) != (rva == 0x1f660 ? 0x94 : 0xd0)
                        || (getByte(pc.add(14)) & 0xff) != 0xe9
                        || rva + 19 + getInt(pc.add(15)) != 0x1f150) {
                    throw new IllegalStateException("Unexpected Behavior curve jump at " + pc);
                }
            }
            for (int rva : new int[] {0x1f5b0, 0x1f660, 0x1f680, 0x1f700, 0x1f780, 0x1f8a0}) {
                aligned.add(base.add(rva));
            }
            checkCameraSwitch(0x434ed, 0x43580);
            checkCameraSwitch(0x437a9, 0x438d4);
            checkCameraSwitch(0x439d5, 0x43a10);
            checkCameraSwitch(0x44603, 0x44888);
            checkCameraSwitch(0x446d3, 0x448a8);
            for (int rva : new int[] {0x43490, 0x434d0, 0x435a0, 0x43690, 0x43790, 0x43900,
                    0x43960, 0x439b0, 0x43a30, 0x43a50, 0x43ea0, 0x44320, 0x445c0}) {
                aligned.add(base.add(rva));
            }
            // Standalone routine after RET 8 and alignment, ending in RET 10h.
            // Its three atexit calls are invisible until the code is disassembled.
            targets.add(base.add(0x1e430));
        }
        if (currentProgram.getName().equals("iron3d.dll")) {
            checkCameraSwitch(0xcd26d, 0xcd300);
            checkCameraSwitch(0xcd529, 0xcd658);
            checkCameraSwitch(0xcd755, 0xcd790);
            checkCameraSwitch(0xce5e0, 0xce864);
            checkCameraSwitch(0xce6b4, 0xce884);
            // Two tail jumps at cd7ba/cd7bf. Each destination also has
            // independent CALLs in the methods at ce2d0 and ce580.
            Function dispatcher = getFunctionAt(base.add(0xcd7b0));
            if (dispatcher != null) {
                dispatcher.setBody(new AddressSet(base.add(0xcd7b0), base.add(0xcd7c3)));
            }
            for (int rva : new int[] {0xcd210, 0xcd250, 0xcd320, 0xcd410, 0xcd510, 0xcd6e0,
                    0xcd730, 0xcd7b0, 0xcd7d0, 0xcdd50, 0xce2d0, 0xce580}) {
                aligned.add(base.add(rva));
            }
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
        targets.addAll(aligned);
    }

    // The hand-written section in Ngi32.dll also uses MOV EDI,EDI and
    // LEA reg,[reg+0]. Match complete encodings within a single alignment gap.
    private static final Pattern ALIGNMENT = Pattern.compile(
        "(?:90|8bff|8d4900|8d642400|8d9b00000000|8da42400000000)*");

    private boolean isPadding(Address start, Address next) throws Exception {
        int length = (int) next.subtract(start);
        return length == 0 || (length > 0 && length <= 15
            && ALIGNMENT.matcher(HexFormat.of().formatHex(getBytes(start, length))).matches());
    }

    // In a bounds check the last block can end at the call itself. RET 8
    // inside the CRT routine is unreachable after noncontinuable RaiseException.
    private boolean endsWithThrow(Address end) throws Exception {
        Address call = end.subtract(4);
        if (getByte(call) != (byte) 0xe8) {
            return false;
        }
        Function callee = getFunctionAt(end.next().addWrap(getInt(call.next())));
        return callee != null && callee.hasNoReturn() && callee.getName().equals("__CxxThrowException@8");
    }

    // GOG MSVC leaves runs of methods without direct callers between known functions.
    // Work from actual bodies: an entry plus its size need not be the end.
    private boolean findAlignedFunctions(Map<Address, Function> functions, Set<Address> targets)
            throws Exception {
        var text = currentProgram.getMemory().getBlock(".text");
        var free = new AddressSet(text.getStart(), text.getEnd());
        for (Function function : functions.values()) {
            free.delete(function.getBody());
        }
        boolean changed = false;
        for (var range : free.getAddressRanges()) {
            monitor.checkCancelled();
            Address cursor = range.getMinAddress();
            Address next = range.getMaxAddress().next();
            if (!functions.containsKey(next) || next.getOffset() % 16 != 0) {
                continue;
            }
            var previous = getInstructionBefore(cursor);
            if (previous == null || !previous.getMaxAddress().next().equals(cursor)
                    || !(previous.getMnemonicString().equals("RET")
                        || (previous.getMnemonicString().equals("CALL")
                            && endsWithThrow(previous.getMaxAddress())))) {
                continue;
            }
            Address end = range.getMaxAddress();
            while (end.compareTo(cursor) >= 0 && next.subtract(end) <= 16) {
                if ((getByte(end) == (byte) 0xc3 || (end.subtract(cursor) >= 2
                        && getByte(end.subtract(2)) == (byte) 0xc2
                        && getByte(end) == 0 && (getByte(end.previous()) & 3) == 0)
                        || (end.subtract(cursor) >= 4 && endsWithThrow(end)))
                        && isPadding(end.next(), next)) {
                    break;
                }
                end = end.previous();
            }
            if (end.compareTo(cursor) < 0 || next.subtract(end) > 16) {
                continue;
            }
            while (cursor.compareTo(end) <= 0) {
                Address entry = cursor.add((-cursor.getOffset()) & 15);
                if (entry.compareTo(end) > 0 || !isPadding(cursor, entry)
                        || getByte(entry) == (byte) 0x90 || !isCodeCandidate(entry)
                        || currentProgram.getListing().getDefinedDataAt(entry) != null) {
                    break;
                }
                // Six pushes and four pops before RET 0xc. No independent
                // caller established for this fragment of hand-written code.
                if (currentProgram.getName().equals("Ngi32.dll")
                        && entry.subtract(currentProgram.getImageBase()) == 0x1b630) {
                    break;
                }
                discoverFunction(entry);
                Function function = getFunctionAt(entry);
                if (function == null) {
                    throw new IllegalStateException("Cannot disassemble aligned entry " + entry);
                }
                var body = function.getBody();
                var last = getInstructionContaining(body.getMaxAddress());
                if (body.getMinAddress().compareTo(entry) < 0 || body.getMaxAddress().compareTo(end) > 0
                        || last == null || last.hasFallthrough()
                        || !(last.getMnemonicString().equals("RET") || last.getMnemonicString().equals("JMP")
                            || last.getMnemonicString().equals("CALL"))) {
                    throw new IllegalStateException("Check aligned function boundary at " + entry);
                }
                targets.add(entry);
                changed = true;
                cursor = body.getMaxAddress().next();
            }
        }
        return changed;
    }

    // Recheck after the analyzers have followed calls and reconstructed switches.
    private void checkAlignedBody(Address entry) throws Exception {
        Function function = getFunctionAt(entry);
        if (function == null) {
            throw new IllegalStateException("Lost aligned entry " + entry);
        }
        var body = function.getBody();
        var instructions = currentProgram.getListing().getInstructions(body, true);
        long bytes = 0;
        while (instructions.hasNext()) {
            monitor.checkCancelled();
            var instruction = instructions.next();
            bytes += instruction.getLength();
            Address pc = instruction.getAddress();
            Address next = instruction.getFallThrough();
            if (next != null && !body.contains(next)) {
                throw new IllegalStateException("Fall-through outside " + entry + " at " + pc);
            }
            if (!pc.equals(entry)) {
                for (var ref : getReferencesTo(pc)) {
                    if (ref.getReferenceType().isFlow() && !body.contains(ref.getFromAddress())) {
                        throw new IllegalStateException("External branch into " + entry + " at " + pc);
                    }
                }
            }
        }
        if (bytes != body.getNumAddresses()) {
            throw new IllegalStateException("Incomplete instruction coverage at " + entry);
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

    private String importJump(Function function, long first, long limit) throws Exception {
        Address pc = function.getEntryPoint();
        long slot = Integer.toUnsignedLong(getInt(pc.add(2))) - currentProgram.getImageBase().getOffset();
        if (function.getBody().getNumAddresses() != 6 || getShort(pc) != 0x25ff
                || slot < first || slot >= limit || slot % 4 != 0) {
            throw new IllegalStateException("Unexpected import jump at " + pc);
        }
        return "thunk";
    }

    private String joystickClass(Function function) throws Exception {
        long offset = function.getEntryPoint().subtract(currentProgram.getImageBase());
        if (offset == 0x2130 || offset == 0x4be0) {
            return importJump(function, 0x5000, 0x50cc);
        }
        // DllMain at 0x1e50 is called from 0x225a during DLL startup.
        return offset == 0x1e50 || offset >= 0x2136 ? "crt" : "engine";
    }

    private String netClass(Function function) throws Exception {
        Address pc = function.getEntryPoint();
        long offset = pc.subtract(currentProgram.getImageBase());
        if ((offset >= 0x7e30 && offset < 0x7e54) || offset == 0xdb94) {
            return importJump(function, 0xe000, 0xe128);
        }
        if (offset == 0x14f0 || offset == 0x1530 || offset == 0x4060) {
            long target = offset == 0x4060 ? 0x26b0 : offset + 0x10;
            if (function.getBody().getNumAddresses() != 5 || getByte(pc) != (byte) 0xe9
                    || offset + 5 + getInt(pc.next()) != target) {
                throw new IllegalStateException("Unexpected Net jump at " + pc);
            }
            return "thunk";
        }
        // DllMain, static list construction and atexit cleanup, then list
        // iterator/erase helpers and the rest of the MSVC runtime.
        if (offset == 0x1570 || (offset >= 0x48e0 && offset < 0x4990) || offset >= 0x7d90) {
            return "crt";
        }
        return "engine";
    }

    // GOG Ngi32.dll. The last fast procedure has RET 4 at 0x2a4d4. The import
    // jumps preceding the MSVC runtime and RtlUnwind inside it use FF 25.
    private String ngiClass(Function function) throws Exception {
        Address base = currentProgram.getImageBase();
        Address pc = function.getEntryPoint();
        long offset = pc.subtract(base);
        if ((offset >= 0x2a4d8 && offset < 0x2a514) || offset == 0x307a0) {
            return importJump(function, 0x31000, 0x311b0);
        }
        // Scope table of the CPU feature check (0x15a90). The filter is
        // runtime code. The handler reuses the parent's stack frame.
        if (offset == 0x15b9d || offset == 0x15ba3) {
            Address slot = base.add(offset == 0x15b9d ? 0x3198c : 0x31990);
            if (Integer.toUnsignedLong(getInt(slot)) != pc.getOffset()) {
                throw new IllegalStateException("Unexpected Ngi32 scope table at " + slot);
            }
            return offset == 0x15b9d ? "crt" : "eh";
        }
        // DllMainCRTStartup at 0x2b095 calls the engine DllMain at 0x2d70.
        return offset >= 0x2a514 || offset == 0x2d70 ? "crt" : "engine";
    }

    private void writeLedger(Path output, Map<Address, Function> functions) throws Exception {
        String module = currentProgram.getName();
        boolean classified = module.equals("Ngi32.dll") || module.equals("Joystick.dll")
            || module.equals("Net.dll");
        StringBuilder tsv = new StringBuilder(classified ? "rva\tsize\tname\tclass\tstatus\trust\n"
            : "rva\tsize\tname\tstatus\trust\n");
        for (Function function : functions.values()) {
            String name = function.getName();
            if (name.indexOf('\t') >= 0 || name.indexOf('\r') >= 0 || name.indexOf('\n') >= 0) {
                throw new IllegalStateException("Function name cannot be written to TSV at "
                    + function.getEntryPoint());
            }
            tsv.append(rva(function.getEntryPoint())).append('\t')
                .append(function.getBody().getNumAddresses()).append('\t')
                .append(name).append('\t');
            if (classified) {
                String kind = switch (module) {
                    case "Ngi32.dll" -> ngiClass(function);
                    case "Joystick.dll" -> joystickClass(function);
                    case "Net.dll" -> netClass(function);
                    default -> throw new IllegalStateException(module);
                };
                tsv.append(kind).append('\t');
            }
            tsv.append("none\t-\n");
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
