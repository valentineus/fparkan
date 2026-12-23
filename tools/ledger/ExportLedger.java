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
        return offset >= 0x2a514 ? "crt" : "engine";
    }

    // Exception tables written by MSVC. An __ehhandler stub is
    // B8 <FuncInfo> E9 <__CxxFrameHandler>; its FuncInfo (magic 0x19930520)
    // names the Unwind actions and Catch handlers. A _except_handler3 frame
    // pushes -1, the scope table and the handler; a 12-byte scope entry holds
    // the enclosing level, the filter (0 for __finally) and the handler.
    // Stubs, funclets and scope handlers belong to their parent frame (eh),
    // filters are runtime code (crt).
    private Set<Long> ehEntries;
    private Set<Long> sehFilters;

    private void scanExceptionTables(Map<Address, Function> functions) throws Exception {
        Address base = currentProgram.getImageBase();
        Memory memory = currentProgram.getMemory();
        RelocationTable relocations = currentProgram.getRelocationTable();
        boolean relocated = relocations.getSize() > 0;
        MemoryBlock text = memory.getBlock(".text");
        long first = text.getStart().subtract(base);
        long limit = text.getEnd().subtract(base) + 1;
        Set<Long> entries = new TreeSet<>();
        for (Address entry : functions.keySet()) {
            entries.add(entry.subtract(base));
        }
        ehEntries = new TreeSet<>();
        sehFilters = new TreeSet<>();
        Set<Long> handlers = new TreeSet<>();
        for (Function function : functions.values()) {
            Address pc = function.getEntryPoint();
            if (function.getBody().getNumAddresses() != 10 || getByte(pc) != (byte) 0xb8
                    || getByte(pc.add(5)) != (byte) 0xe9
                    || (relocated && !hasHighLow(relocations, pc.add(1)))) {
                continue;
            }
            Address info = pointer(pc.add(1));
            MemoryBlock block = memory.getBlock(info);
            if (block == null || !block.isInitialized() || getInt(info) != 0x19930520) {
                continue;
            }
            ehEntries.add(pc.subtract(base));
            int states = getInt(info.add(4));
            for (int state = 0; state < states; state++) {
                Address action = pointer(pointer(info.add(8)).add(8L * state + 4));
                if (action.getOffset() != 0) {
                    handlers.add(action.subtract(base));
                }
            }
            int tries = getInt(info.add(12));
            for (int index = 0; index < tries; index++) {
                Address entry = pointer(info.add(16)).add(20L * index);
                int catches = getInt(entry.add(12));
                for (int handler = 0; handler < catches; handler++) {
                    handlers.add(pointer(pointer(entry.add(16)).add(16L * handler + 12)).subtract(base));
                }
            }
        }
        byte[] code = new byte[(int) (limit - first)];
        memory.getBytes(text.getStart(), code);
        for (int i = 0; i + 12 <= code.length; i++) {
            if (code[i] != 0x6a || code[i + 1] != (byte) 0xff || code[i + 2] != 0x68
                    || code[i + 7] != 0x68) {
                continue;
            }
            Address push = text.getStart().add(i);
            if (relocated && (!hasHighLow(relocations, push.add(3))
                    || !hasHighLow(relocations, push.add(8)))) {
                continue;
            }
            Address table = pointer(push.add(3));
            long handler3 = pointer(push.add(8)).subtract(base);
            MemoryBlock block = memory.getBlock(table);
            if (block == null || !(".rdata".equals(block.getName()) || ".data".equals(block.getName()))
                    || handler3 < first || handler3 >= limit) {
                continue;
            }
            // The tables lie next to each other and their length is not
            // stored; reading on into a neighbour adds the same entries.
            for (int level = 0; ; level++) {
                Address scope = table.add(12L * level);
                if (!block.contains(scope.add(11))) {
                    break;
                }
                int enclosing = getInt(scope);
                long filter = Integer.toUnsignedLong(getInt(scope.add(4)));
                long handler = Integer.toUnsignedLong(getInt(scope.add(8)));
                filter = filter == 0 ? 0 : filter - base.getOffset();
                handler -= base.getOffset();
                if (enclosing < -1 || enclosing >= level
                        || (filter != 0 && (filter < first || filter >= limit))
                        || handler < first || handler >= limit
                        || (relocated && !hasHighLow(relocations, scope.add(8)))) {
                    break;
                }
                if (filter != 0) {
                    sehFilters.add(filter);
                }
                handlers.add(handler);
            }
        }
        for (long entry : handlers) {
            if (!entries.contains(entry) || sehFilters.contains(entry)) {
                throw new IllegalStateException("Unexpected exception handler at RVA "
                    + Long.toHexString(entry));
            }
        }
        for (long entry : sehFilters) {
            if (!entries.contains(entry)) {
                throw new IllegalStateException("Unexpected SEH filter at RVA "
                    + Long.toHexString(entry));
            }
        }
        ehEntries.addAll(handlers);
    }

    private Address pointer(Address slot) throws Exception {
        return currentProgram.getImageBase().getNewAddress(Integer.toUnsignedLong(getInt(slot)));
    }

    // A library region starts with a known runtime routine: _purecall
    // (6A 19 E8, _amsg_exit), operator delete (FF 74 24 04 E8, free), CRT
    // initialization (E8 13000000 E8, _fpmath), _onexit (56 FF 35) and so on.
    private void checkStart(long offset, String bytes) throws Exception {
        Address pc = currentProgram.getImageBase().add(offset);
        if (getFunctionAt(pc) == null) {
            throw new IllegalStateException("No function at region start " + pc);
        }
        for (int i = 0; i < bytes.length() / 2; i++) {
            String pair = bytes.substring(2 * i, 2 * i + 2);
            if (!pair.equals("??") && getByte(pc.add(i)) != (byte) Integer.parseInt(pair, 16)) {
                throw new IllegalStateException("Unexpected region start at " + pc);
            }
        }
    }

    // DllMain is called once from DllMainCRTStartup (the PE entry point).
    // Where it only stores the module handle or returns TRUE it is runtime
    // housekeeping; a DllMain that builds engine objects stays engine.
    private String dllMain(Function function, long size) throws Exception {
        Address base = currentProgram.getImageBase();
        Address startup = base.add(getInt(base.add(getInt(base.add(0x3c)) + 0x28)));
        boolean called = false;
        for (Reference ref : getReferencesTo(function.getEntryPoint())) {
            Function caller = getFunctionContaining(ref.getFromAddress());
            called |= ref.getReferenceType().isCall() && caller != null
                && caller.getEntryPoint().equals(startup);
        }
        if (!called || function.getBody().getNumAddresses() != size) {
            throw new IllegalStateException("Unexpected DllMain at " + function.getEntryPoint());
        }
        return "crt";
    }

    // The MSVC C++ library (libcpmt) inside engine object files. The compiler
    // emits every stream, locale facet and string template it instantiates
    // as a COMDAT of the object file that first needs it; the linker keeps
    // one copy, so whole library classes lie among engine functions.
    //
    // A module lists the library entries, the library vtables and the
    // library throwers. An entry is proven when it fills a slot of a proven
    // vtable; when a runtime function or a proven entry calls, jumps to or
    // takes its address; when it calls a thrower (_Xlen, _Xran,
    // ios_base::clear); or when it is a root whose body bytes match the
    // recorded CRC-32. A vtable with a std:: RTTI name is proven by the name;
    // one without RTTI when a runtime function or a proven entry stores it.
    // Every listed entry must be proven, every vtable slot must be listed,
    // shared or runtime code, and no proven entry may reach an unlisted
    // engine function. A shared body is a function the linker folded with
    // an identical engine body (one-instruction bodies or a destructor that
    // engine code uses as well); it stays engine and must have such an
    // engine user.
    private record LibraryVtable(long rva, int slots, String rtti) {}

    private record LibraryRoot(long rva, long size, long crc) {}

    private record Library(long[] listed, long[] throwers, LibraryVtable[] vtables,
            LibraryRoot[] roots, long[] shared, java.util.function.LongPredicate engine) {}

    private Set<Long> library;
    private Map<Address, Function> ledgerFunctions;

    private boolean isLibrary(Function function, Library spec) throws Exception {
        if (library == null) {
            library = proveLibrary(spec);
        }
        return library.contains(function.getEntryPoint().subtract(currentProgram.getImageBase()));
    }

    private Set<Long> proveLibrary(Library spec) throws Exception {
        Address base = currentProgram.getImageBase();
        java.util.function.LongPredicate engine = spec.engine();
        Set<Long> thrown = new TreeSet<>();
        for (long thrower : spec.throwers()) {
            if (engine.test(thrower) || getFunctionAt(base.add(thrower)) == null) {
                throw new IllegalStateException("Unexpected thrower at RVA "
                    + Long.toHexString(thrower));
            }
            thrown.add(thrower);
        }
        Set<Long> listed = new TreeSet<>();
        for (long entry : spec.listed()) {
            if (!engine.test(entry) || getFunctionAt(base.add(entry)) == null
                    || ehEntries.contains(entry) || !listed.add(entry)) {
                throw new IllegalStateException("Unexpected library entry at RVA "
                    + Long.toHexString(entry));
            }
        }
        Set<Long> shared = new TreeSet<>();
        for (long entry : spec.shared()) {
            if (!engine.test(entry) || getFunctionAt(base.add(entry)) == null
                    || listed.contains(entry) || !shared.add(entry)) {
                throw new IllegalStateException("Unexpected shared body at RVA "
                    + Long.toHexString(entry));
            }
        }
        // Vtable slots and the address ranges they occupy.
        Map<Long, long[]> slots = new LinkedHashMap<>();
        Set<Long> named = new TreeSet<>();
        AddressSet tables = new AddressSet();
        for (LibraryVtable table : spec.vtables()) {
            Address at = base.add(table.rva());
            MemoryBlock block = currentProgram.getMemory().getBlock(at);
            if (block == null || !".rdata".equals(block.getName()) || table.slots() < 1
                    || slots.containsKey(table.rva())) {
                throw new IllegalStateException("Unexpected library vtable at " + at);
            }
            long[] entries = new long[table.slots()];
            for (int i = 0; i < entries.length; i++) {
                Address target = pointer(at.add(4L * i));
                entries[i] = target.subtract(base);
                if (getFunctionAt(target) == null) {
                    throw new IllegalStateException("Vtable slot " + at.add(4L * i)
                        + " is not a function entry");
                }
                if (engine.test(entries[i]) && !listed.contains(entries[i])
                        && !shared.contains(entries[i])) {
                    throw new IllegalStateException("Unlisted library vtable slot "
                        + at.add(4L * i) + " -> RVA " + Long.toHexString(entries[i]));
                }
            }
            if (table.rtti() != null) {
                // Complete object locator: signature 0, then the type
                // descriptor whose decorated name starts at offset 8.
                Address locator = pointer(at.subtract(4));
                Address type = pointer(locator.add(12));
                byte[] name = new byte[table.rtti().length() + 1];
                currentProgram.getMemory().getBytes(type.add(8), name);
                String actual = new String(name, 0, name.length - 1, StandardCharsets.US_ASCII);
                if (getInt(locator) != 0 || !actual.equals(table.rtti()) || name[name.length - 1] != 0) {
                    throw new IllegalStateException("Unexpected RTTI name of vtable " + at);
                }
                named.add(table.rva());
            }
            slots.put(table.rva(), entries);
            tables.add(at, at.add(4L * table.slots() - 1));
        }
        // Who calls, jumps to or takes the address of each entry and vtable.
        Set<Long> watched = new TreeSet<>(listed);
        watched.addAll(slots.keySet());
        watched.addAll(shared);
        Map<Long, Set<Long>> sources = new LinkedHashMap<>();
        Map<Long, Set<Long>> targets = new LinkedHashMap<>();
        Listing listing = currentProgram.getListing();
        for (Function function : ledgerFunctions.values()) {
            long from = function.getEntryPoint().subtract(base);
            Set<Long> reached = new TreeSet<>();
            var instructions = listing.getInstructions(function.getBody(), true);
            while (instructions.hasNext()) {
                var instruction = instructions.next();
                for (Reference ref : instruction.getReferencesFrom()) {
                    Address to = ref.getToAddress();
                    if (to.isMemoryAddress() && to.getAddressSpace().equals(base.getAddressSpace())) {
                        reached.add(to.subtract(base));
                    }
                }
                for (int op = 0; op < instruction.getNumOperands(); op++) {
                    for (Object object : instruction.getOpObjects(op)) {
                        if (object instanceof ghidra.program.model.scalar.Scalar scalar) {
                            long value = scalar.getUnsignedValue() - base.getOffset();
                            if (value >= 0 && value <= 0xffff_ffffL) {
                                reached.add(value);
                            }
                        }
                    }
                }
            }
            reached.remove(from);
            targets.put(from, reached);
            for (long to : reached) {
                if (watched.contains(to)) {
                    sources.computeIfAbsent(to, key -> new TreeSet<>()).add(from);
                }
            }
        }
        Set<Long> proven = new TreeSet<>();
        for (LibraryRoot root : spec.roots()) {
            Function function = getFunctionAt(base.add(root.rva()));
            if (!listed.contains(root.rva()) || function == null
                    || function.getBody().getNumAddresses() != root.size()) {
                throw new IllegalStateException("Unexpected library root at RVA "
                    + Long.toHexString(root.rva()));
            }
            java.util.zip.CRC32 crc = new java.util.zip.CRC32();
            for (var range : function.getBody()) {
                byte[] bytes = new byte[(int) range.getLength()];
                currentProgram.getMemory().getBytes(range.getMinAddress(), bytes);
                crc.update(bytes);
            }
            if (crc.getValue() != root.crc()) {
                throw new IllegalStateException("Library root at RVA "
                    + Long.toHexString(root.rva()) + " has CRC-32 "
                    + Long.toHexString(crc.getValue()));
            }
            proven.add(root.rva());
        }
        Set<Long> tablesProven = new TreeSet<>(named);
        java.util.function.LongPredicate trusted = from -> proven.contains(from)
            || (!engine.test(from) && !ehEntries.contains(from));
        boolean changed = true;
        while (changed) {
            changed = false;
            for (long table : slots.keySet()) {
                if (!tablesProven.contains(table)
                        && sources.getOrDefault(table, Set.of()).stream().anyMatch(trusted::test)) {
                    tablesProven.add(table);
                    changed = true;
                }
            }
            for (long entry : listed) {
                if (proven.contains(entry)) {
                    continue;
                }
                boolean ok = sources.getOrDefault(entry, Set.of()).stream().anyMatch(trusted::test);
                for (long table : tablesProven) {
                    for (long slot : slots.get(table)) {
                        ok |= slot == entry;
                    }
                }
                var instructions = listing.getInstructions(getFunctionAt(base.add(entry)).getBody(), true);
                while (!ok && instructions.hasNext()) {
                    for (Reference ref : instructions.next().getReferencesFrom()) {
                        ok |= ref.getReferenceType().isCall()
                            && thrown.contains(ref.getToAddress().subtract(base));
                    }
                }
                if (ok) {
                    proven.add(entry);
                    changed = true;
                }
            }
        }
        if (!proven.equals(listed)) {
            listed.removeAll(proven);
            throw new IllegalStateException("Unproven library entries " + hexList(listed));
        }
        if (!tablesProven.equals(slots.keySet())) {
            Set<Long> rest = new TreeSet<>(slots.keySet());
            rest.removeAll(tablesProven);
            throw new IllegalStateException("Unproven library vtables " + hexList(rest));
        }
        // Library code never reaches engine code except folded shared bodies.
        for (long entry : listed) {
            for (long to : targets.get(entry)) {
                Function callee = getFunctionAt(base.add(to));
                if (callee != null && engine.test(to) && !listed.contains(to) && !shared.contains(to)
                        && !ehEntries.contains(to) && getShort(base.add(to)) != 0x25ff) {
                    throw new IllegalStateException("Library entry RVA " + Long.toHexString(entry)
                        + " reaches engine RVA " + Long.toHexString(to));
                }
            }
        }
        // A shared body needs an engine user: code outside the library or a
        // pointer outside the library vtables.
        for (long entry : shared) {
            boolean used = sources.getOrDefault(entry, Set.of()).stream()
                .anyMatch(from -> engine.test(from) && !listed.contains(from) && !ehEntries.contains(from));
            MemoryBlock rdata = currentProgram.getMemory().getBlock(".rdata");
            for (Address at = rdata.getStart(); !used && at.add(3).compareTo(rdata.getEnd()) <= 0;
                    at = at.add(4)) {
                used = !tables.contains(at)
                    && Integer.toUnsignedLong(getInt(at)) == base.getOffset() + entry;
            }
            if (!used) {
                throw new IllegalStateException("Shared body at RVA " + Long.toHexString(entry)
                    + " has no engine user");
            }
        }
        return proven;
    }

    private static String hexList(Set<Long> values) {
        StringBuilder text = new StringBuilder("[");
        for (long value : values) {
            text.append(text.length() > 1 ? ", " : "").append("0x").append(Long.toHexString(value));
        }
        return text.append(']').toString();
    }

    // Exception parts, then single-jump bodies: JMP rel32, ADD ECX,imm; JMP
    // and the same with the first stack argument reloaded. An FF 25 import
    // jump outside the listed ranges is an error.
    private String libraryClass(Function function, boolean engine) throws Exception {
        Address pc = function.getEntryPoint();
        long offset = pc.subtract(currentProgram.getImageBase());
        if (ehEntries.contains(offset)) {
            return "eh";
        }
        if (sehFilters.contains(offset)) {
            if (engine) {
                throw new IllegalStateException("SEH filter in engine code at " + pc);
            }
            return "crt";
        }
        long size = function.getBody().getNumAddresses();
        if (size >= 2 && getShort(pc) == 0x25ff) {
            throw new IllegalStateException("Unlisted import jump at " + pc);
        }
        boolean jump = size == 5 && getByte(pc) == (byte) 0xe9;
        // MSVC can adjust the secondary interface pointer with ADD or SUB ECX.
        int opcode = (size == 8 || size == 11) ? getShort(pc) & 0xffff : 0;
        boolean adjust = (size == 8 && (opcode == 0xc183 || opcode == 0xe983) && getByte(pc.add(3)) == (byte) 0xe9)
            || (size == 11 && (opcode == 0xc181 || opcode == 0xe981) && getByte(pc.add(6)) == (byte) 0xe9);
        boolean argument = size == 19 && getInt(pc) == 0x0424448b && getShort(pc.add(4)) == (short) 0xc181
            && getInt(pc.add(10)) == 0x04244489 && getByte(pc.add(14)) == (byte) 0xe9;
        if (jump || adjust || argument) {
            Address target = pc.add(size).add(getInt(pc.add(size - 4)));
            if (getFunctionAt(target) == null) {
                throw new IllegalStateException("Jump thunk to a non-entry at " + pc);
            }
            return "thunk";
        }
        return engine ? "engine" : "crt";
    }

    private long offset(Function function) {
        return function.getEntryPoint().subtract(currentProgram.getImageBase());
    }

    // GOG ai.dll. The runtime is a debug-style libcmt (frames with EBP,
    // _malloc_dbg) from operator delete at 0x1d680; it holds CRT rand at
    // 0x1d6d0, the x87 division and remainder fixes and RtlUnwind at 0x339b0.
    private String aiClass(Function function) throws Exception {
        long offset = offset(function);
        if ((offset >= 0x118e0 && offset < 0x1191c) || offset == 0x339b0) {
            return importJump(function, 0x34000, 0x3413c);
        }
        checkStart(0x1d680, "558bec8b450850e8");
        return libraryClass(function, offset < 0x1d680);
    }

    // GOG AniMesh.dll. Import jumps end at 0x19354 with _purecall.
    private String aniMeshClass(Function function) throws Exception {
        long offset = offset(function);
        if ((offset >= 0x192d0 && offset < 0x19354) || offset == 0x1fca0) {
            return importJump(function, 0x20000, 0x20130);
        }
        checkStart(0x19354, "6a19e8");
        if (offset == 0x169e0) {
            return dllMain(function, 31);
        }
        return libraryClass(function, offset < 0x19354);
    }

    // GOG ArealMap.dll. Import jumps at 0x2c8d0 are followed by engine
    // library code; the runtime starts with _purecall at 0x2dda0.
    private String arealMapClass(Function function) throws Exception {
        long offset = offset(function);
        if ((offset >= 0x2c8d0 && offset < 0x2c92a) || offset == 0x37474) {
            return importJump(function, 0x39000, 0x39124);
        }
        checkStart(0x2dda0, "6a19e8");
        return libraryClass(function, offset < 0x2dda0);
    }

    // GOG Behavior.dll. Two import blocks sit between engine libraries; the
    // runtime starts with CRT initialization at 0x4c5a0. RtlUnwind at 0x57310
    // is followed by more runtime (_itoa).
    private String behaviorClass(Function function) throws Exception {
        long offset = offset(function);
        if ((offset >= 0x43360 && offset < 0x433c6) || (offset >= 0x44c90 && offset < 0x44c9c)
                || offset == 0x57310) {
            return importJump(function, 0x59000, 0x5913c);
        }
        checkStart(0x4c5a0, "e813000000e8");
        return libraryClass(function, offset < 0x4c5a0);
    }

    // GOG Control.dll. The runtime starts with CRT initialization right after
    // the import jumps.
    private String controlClass(Function function) throws Exception {
        long offset = offset(function);
        if ((offset >= 0x32d50 && offset < 0x32d92) || offset == 0x3a660) {
            return importJump(function, 0x3b000, 0x3b0e8);
        }
        checkStart(0x32d92, "e813000000e8");
        if (offset == 0x32240) {
            return dllMain(function, 31);
        }
        return libraryClass(function, offset < 0x32d92);
    }

    // GOG Effect.dll. Import jumps end at 0x14840 with _purecall.
    private String effectClass(Function function) throws Exception {
        long offset = offset(function);
        if ((offset >= 0x14810 && offset < 0x14840) || offset == 0x1d190) {
            return importJump(function, 0x1e000, 0x1e0f0);
        }
        checkStart(0x14840, "6a19e8");
        if (offset == 0x14070) {
            return dllMain(function, 31);
        }
        return libraryClass(function, offset < 0x14840);
    }

    // GOG MisLoad.dll. Import jumps at 0x4bd0 sit inside the engine; the
    // runtime starts with operator delete at 0x6b90. Ngi32 imports follow
    // RtlUnwind at 0xd930.
    // Nine basic_string<char> members; each calls _Xlen/_Xran or is called
    // by one that does. The destructor body 0x2590 is folded with the
    // implicit destructor of a 0x14-byte engine structure: engine code
    // passes it to the EH vector iterators at 0x16d8, 0x24dc and 0x3ef4
    // (its constructor 0x1a10 is the twin of 0x4680), so it is a shared
    // body and stays engine. 0x46a0 tidies a string object at +0x10 of an
    // engine structure (pointer at +0x14) and stays engine.
    private static final Library MISLOAD_LIBRARY = new Library(
        new long[] {0x1e50, 0x1f30, 0x2050, 0x20a0, 0x20c0, 0x21e0, 0x22c0, 0x2340, 0x44c0},
        new long[] {0x6b9b, 0x6dc7}, new LibraryVtable[0],
        new LibraryRoot[0], new long[] {0x2590},
        rva -> rva < 0x6b90);

    private String misLoadClass(Function function) throws Exception {
        long offset = offset(function);
        if ((offset >= 0x4bd0 && offset < 0x4bdc) || (offset >= 0xd930 && offset < 0xd942)) {
            return importJump(function, 0xe000, 0xe0e8);
        }
        checkStart(0x6b90, "ff742404e8");
        if (offset == 0x46e0) {
            return dllMain(function, 28);
        }
        if (isLibrary(function, MISLOAD_LIBRARY)) {
            return "crt";
        }
        return libraryClass(function, offset < 0x6b90);
    }

    // GOG Terrain.dll. Two import blocks sit between engine libraries; the
    // runtime starts with operator delete at 0x579c0.
    // basic_string<char> members and uninitialized_fill_n over strings at
    // 0x2c140, a loop around the copy constructor 0x2ce50. The destructor
    // 0x2bd40 is a root as well: besides EH unwind fragments only engine
    // code uses it, as the element destructor of a one-element string
    // array (0x41300 pushes it at 0x41301, 0x41320 passes it to the EH
    // vector destructor iterator 0x57e20). 0x41330 is the compiler-made
    // default-constructor closure of basic_string for that array; only
    // 0x41300 passes it to the EH vector constructor iterator, so it is a
    // root. 0x412c0 tidies a string object at +0x4 of an engine structure
    // (pointer at +0x8) and stays engine.
    private static final Library TERRAIN_LIBRARY = new Library(
        new long[] {
            0x2bd40, 0x2c0b0, 0x2c140, 0x2c170, 0x2c210, 0x2c230, 0x2c3e0, 0x2c460,
            0x2ce50, 0x2cfc0, 0x41330, 0x46da0, 0x46ef0, 0x470f0,
        },
        new long[] {0x579cb, 0x57bf7}, new LibraryVtable[0],
        new LibraryRoot[] {
            new LibraryRoot(0x2bd40, 62, 0xcc977629L), // ~basic_string
            new LibraryRoot(0x2c140, 40, 0xca0e609fL), // uninitialized_fill_n
            new LibraryRoot(0x41330, 20, 0xf6ebdfd7L), // basic_string default-constructor closure
        },
        new long[0],
        rva -> rva < 0x579c0);

    private String terrainClass(Function function) throws Exception {
        long offset = offset(function);
        if ((offset >= 0x54830 && offset < 0x548a2) || (offset >= 0x55e60 && offset < 0x55e72)
                || offset == 0x623c0) {
            return importJump(function, 0x64000, 0x64154);
        }
        checkStart(0x579c0, "ff742404e8");
        if (isLibrary(function, TERRAIN_LIBRARY)) {
            return "crt";
        }
        return libraryClass(function, offset < 0x579c0);
    }

    // GOG Wizard.dll. Import jumps at 0x4000 are followed by an engine
    // exception class; the runtime starts with operator delete at 0x4130.
    private String wizardClass(Function function) throws Exception {
        long offset = offset(function);
        if ((offset >= 0x4000 && offset < 0x4012) || offset == 0xb8a2) {
            return importJump(function, 0xc000, 0xc0d4);
        }
        checkStart(0x4130, "ff742404e8");
        if (offset == 0x2c30) {
            return dllMain(function, 8);
        }
        return libraryClass(function, offset < 0x4130);
    }

    // GOG World3D.dll. DirectInput imports at 0x15580 sit inside the engine;
    // the runtime starts with _onexit after the last import jump.
    private String world3dClass(Function function) throws Exception {
        long offset = offset(function);
        if ((offset >= 0x15580 && offset < 0x1558c) || (offset >= 0x166e0 && offset < 0x1675e)
                || (offset >= 0x1fb00 && offset < 0x1fb0c)) {
            return importJump(function, 0x20000, 0x20190);
        }
        checkStart(0x1675e, "56ff35");
        return libraryClass(function, offset < 0x1675e);
    }

    // GOG iron3d.dll. libcpmt and libcmt lie between operator delete at
    // 0xa62b0 and the engine function at 0xc1960; after RtlUnwind the late
    // runtime starts with std::uncaught_exception (XOR AL,AL; RET) at 0xcec9c.
    //
    // The library among engine functions: ios_base, basic_ios, basic_istream
    // (ipfx, read, get, getline), basic_ifstream and basic_filebuf with
    // basic_streambuf, locale::id, facet, ctype<char>, codecvt<char>,
    // num_put<char>, bad_cast, basic_string<char> and, at 0xc6670..0xc7c00,
    // basic_ofstream, the ostream sentry (opfx, osfx), operator<< for
    // numbers and C strings, plus jump-only fragments of these.
    // The time-stamp class 0xc6610..0xc6650 and the vectors of engine
    // structures between them stay engine, and so do the STLport string
    // inserter 0xc78d0 and its fill 0xc7c60 (start, finish, end of storage). 0x275e0 (MOV AL,1), 0x275f0
    // (MOV EAX,1), 0x3c270 (XOR EAX,EAX) and 0x3c280 (RET 4) are shared.
    private static final Library IRON3D_LIBRARY = new Library(
        new long[] {
            0x22120, 0x22130, 0x22170, 0x23c50, 0x23c60, 0x23c90, 0x23ca0, 0x23d34,
            0x23ff0, 0x240f0, 0x24110, 0x24130, 0x24170, 0x24180, 0x24190, 0x241c0,
            0x24260, 0x24310, 0x24340, 0x24370, 0x24380, 0x244b0, 0x24690, 0x24830,
            0x24860, 0x24a50, 0x24ae0, 0x24c60, 0x24c90, 0x24cb0, 0x24cd0, 0x24d00,
            0x24d60, 0x24d90, 0x24db0, 0x24e00, 0x24f40, 0x24f50, 0x24f70, 0x24f90,
            0x24fb0, 0x24fc0, 0x250b0, 0x250c0, 0x250e0, 0x250f0, 0x25110, 0x25140,
            0x25160, 0x25190, 0x251b0, 0x251e0, 0x25210, 0x25220, 0x252d0, 0x25540,
            0x25560, 0x25580, 0x255a0, 0x2570f, 0x25a80, 0x25c10, 0x25ce0, 0x25d80,
            0x25da0, 0x25e20, 0x25f40, 0x26060, 0x26140, 0x26160, 0x26310, 0x26330,
            0x263b0, 0x26440, 0x26470, 0x264d0, 0x26500, 0x26520, 0x27390, 0x27570,
            0x27600, 0x27620, 0x27640, 0x27660, 0x27690, 0x276c0, 0x276f0, 0x69b60,
            0x69ba0, 0xc6670, 0xc6690, 0xc66a0, 0xc6812, 0xc68b0, 0xc6a27, 0xc6d40,
            0xc6e40, 0xc6e70, 0xc6ee0, 0xc6f99, 0xc7080, 0xc7100, 0xc7640, 0xc7824,
            0xc7c00,
        },
        new long[] {0xa62bb, 0xa677a},
        new LibraryVtable[] {
            new LibraryVtable(0xe5950, 1, null), // basic_ifstream<char>
            new LibraryVtable(0xe6a58, 1, ".?AVios_base@std@@"),
            new LibraryVtable(0xe6ac8, 1, ".?AVfacet@locale@std@@"),
            new LibraryVtable(0xe6ad0, 7, ".?AV?$codecvt@DDH@std@@"),
            new LibraryVtable(0xe6b58, 5, ".?AV?$ctype@D@std@@"),
            new LibraryVtable(0xe6ba8, 3, ".?AVbad_cast@std@@"),
            new LibraryVtable(0xe6c18, 1, ".?AV?$basic_istream@DU?$char_traits@D@std@@@std@@"),
            new LibraryVtable(0xe6c28, 1, ".?AV?$basic_ios@DU?$char_traits@D@std@@@std@@"),
            new LibraryVtable(0xe6c38, 13, ".?AV?$basic_filebuf@DU?$char_traits@D@std@@@std@@"),
            new LibraryVtable(0xe6c70, 13, ".?AV?$basic_streambuf@DU?$char_traits@D@std@@@std@@"),
            new LibraryVtable(0xe80a4, 1, null), // basic_ofstream<char>
        },
        new LibraryRoot[] {
            new LibraryRoot(0x22120, 16, 0xc1d480f4L), // ios_base::ios_base
            new LibraryRoot(0x22170, 19, 0xf143ad7dL), // ~basic_ifstream
            new LibraryRoot(0x23c90, 15, 0xf41a216eL), // ~basic_istream
            new LibraryRoot(0x23ca0, 101, 0xbde87133L), // istream::read
            new LibraryRoot(0x24e00, 310, 0xba55fa7bL), // use_facet<ctype<char>>
            new LibraryRoot(0x25210, 16, 0x1d6d3fe7L), // basic_ios::basic_ios
            new LibraryRoot(0x255a0, 323, 0xa495d4e3L), // istream::getline
            new LibraryRoot(0x25c10, 208, 0x045d6114L), // filebuf::open
            new LibraryRoot(0xc6670, 19, 0x9b93b698L), // ~basic_ofstream
            new LibraryRoot(0xc6690, 15, 0x3e63faa9L), // ~basic_ostream
            new LibraryRoot(0xc66a0, 326, 0x7b9bffc3L), // ostream::operator<<
            new LibraryRoot(0xc68b0, 331, 0xdb25b3ecL), // ostream::operator<<
            new LibraryRoot(0xc6ee0, 138, 0x04ce683aL), // istream::get
            new LibraryRoot(0xc7640, 435, 0xbe52115cL), // operator<<(ostream&, const char*)
        },
        new long[] {0x275e0, 0x275f0, 0x3c270, 0x3c280},
        rva -> rva < 0xa62b0 || (rva >= 0xc1960 && rva < 0xcec9c));

    private String iron3dClass(Function function) throws Exception {
        long offset = offset(function);
        if ((offset >= 0xccfe0 && offset < 0xcd148) || (offset >= 0xcec90 && offset < 0xcec9c)) {
            return importJump(function, 0xe4000, 0xe42e0);
        }
        checkStart(0xa62b0, "ff742404e8");
        checkStart(0xc1960, "6aff68");
        checkStart(0xcec9c, "32c0c3");
        if (offset == 0x5c260) {
            return dllMain(function, 31);
        }
        if (isLibrary(function, IRON3D_LIBRARY)) {
            return "crt";
        }
        return libraryClass(function, IRON3D_LIBRARY.engine().test(offset));
    }

    // GOG iron_3d.exe. WinMain and its static initializers come first; the
    // runtime starts with _onexit at 0x13d0.
    private String iron3dExeClass(Function function) throws Exception {
        long offset = offset(function);
        if (offset == 0x4118) {
            return importJump(function, 0x5000, 0x50c0);
        }
        checkStart(0x13d0, "56ff35");
        return libraryClass(function, offset < 0x13d0);
    }

    // GOG services.dll. The runtime between operator delete at 0x12310 and
    // the engine function at 0x18840; the import jumps end with RtlUnwind and
    // libcpmt follows from 0x24564 (an EH prolog: MOV EAX; CALL).
    //
    // The library among engine functions, 0x1cf00..0x22490: ios_base,
    // basic_ios, basic_istream and basic_ostream with their sentries,
    // basic_ifstream, basic_ofstream, basic_filebuf with basic_streambuf,
    // locale::id, facet, ctype<char>, codecvt<char>, numpunct<char>,
    // num_put<char>, bad_cast, basic_string<char> and the facet cleanups
    // that atexit receives, plus jump-only fragments. The time-stamp class
    // 0x1d150..0x1d190 and the vectors of engine structures between them
    // stay engine, and so do the STLport string inserter 0x204f0 and its
    // fill 0x224f0 (start, finish, end of storage). 0x33f0
    // (XOR EAX,EAX), 0x3400 (RET 4) and 0x7b50 (MOV EAX,1) are shared. The
    // vtables of basic_ios and the streams carry no RTTI here.
    private static final Library SERVICES_LIBRARY = new Library(
        new long[] {
            0x1cf00, 0x1d1b0, 0x1d1d0, 0x1d290, 0x1d2a0, 0x1d4d0, 0x1d4e0, 0x1d500,
            0x1d520, 0x1d540, 0x1d560, 0x1d580, 0x1d5a0, 0x1d702, 0x1d7d0, 0x1d7e0,
            0x1d810, 0x1d820, 0x1d8d0, 0x1d8e0, 0x1d910, 0x1d920, 0x1dc30, 0x1dd30,
            0x1dd70, 0x1dd80, 0x1dd90, 0x1ddc0, 0x1de80, 0x1df40, 0x1df90, 0x1dfe0,
            0x1dff0, 0x1e110, 0x1e2d0, 0x1e460, 0x1e490, 0x1e670, 0x1e720, 0x1e8c0,
            0x1e8f0, 0x1e910, 0x1ea10, 0x1ea40, 0x1ea60, 0x1ea90, 0x1eab0, 0x1eae0,
            0x1eb00, 0x1eb30, 0x1eb80, 0x1ebf0, 0x1ecac, 0x1ecf0, 0x1ef70, 0x1ef90,
            0x1efb0, 0x1f0b0, 0x1f0d0, 0x1f0e0, 0x1f100, 0x1f140, 0x1f160, 0x1f1a0,
            0x1f1c0, 0x1f1f0, 0x1f2f0, 0x1f470, 0x1f520, 0x1f5c0, 0x1f5e0, 0x1f630,
            0x1f750, 0x1f7e0, 0x1f860, 0x1f8c0, 0x1f8e0, 0x1f940, 0x1fa20, 0x1fa40,
            0x1fc10, 0x1fc20, 0x1fc40, 0x1fcba, 0x1fd60, 0x1fd90, 0x20260, 0x20449,
            0x20980, 0x20a40, 0x20aa0, 0x20d60, 0x20da0, 0x20fb0, 0x21000, 0x210b0,
            0x21160, 0x21250, 0x21340, 0x21520, 0x21910, 0x21d30, 0x21db0, 0x21dd0,
            0x21df0, 0x21e00, 0x21e60, 0x21e80, 0x21ef0, 0x21f00, 0x21f20, 0x21f40,
            0x21f60, 0x21f70, 0x22090, 0x220a0, 0x220b0, 0x22140, 0x221d0, 0x22260,
            0x22280, 0x222b0, 0x222e0, 0x22310, 0x22340, 0x22370, 0x223d0, 0x22430,
            0x22490,
        },
        new long[] {0x24564, 0x24ceb, 0x24f0a},
        new LibraryVtable[] {
            new LibraryVtable(0x3a9cc, 1, null), // basic_ios<char>
            new LibraryVtable(0x3a9d4, 1, null), // basic_ifstream<char>
            new LibraryVtable(0x3a9e0, 1, null), // basic_istream<char>
            new LibraryVtable(0x3a9e4, 1, null), // basic_ostream<char>
            new LibraryVtable(0x3a9ec, 1, null), // basic_ofstream<char>
            new LibraryVtable(0x3aa08, 13, null), // basic_streambuf<char>
            new LibraryVtable(0x3aa3c, 13, null), // basic_filebuf<char>
            new LibraryVtable(0x3aae0, 1, ".?AVios_base@std@@"),
            new LibraryVtable(0x3ab54, 1, ".?AVfacet@locale@std@@"),
            new LibraryVtable(0x3abb4, 7, ".?AV?$codecvt@DDH@std@@"),
            new LibraryVtable(0x3abd4, 6, ".?AV?$numpunct@D@std@@"),
            new LibraryVtable(0x3abf0, 7,
                ".?AV?$num_put@DV?$ostreambuf_iterator@DU?$char_traits@D@std@@@std@@@std@@"),
            new LibraryVtable(0x3ac3c, 5, ".?AV?$ctype@D@std@@"),
            new LibraryVtable(0x3ac6c, 3, ".?AVbad_cast@std@@"),
        },
        new LibraryRoot[] {
            new LibraryRoot(0x1cf00, 20, 0x2f9f970fL), // ~basic_ifstream
            new LibraryRoot(0x1d1b0, 20, 0x4f818cacL), // ~basic_ofstream
            new LibraryRoot(0x1d290, 15, 0x6bbd39d5L), // ~basic_ostream
            new LibraryRoot(0x1d5a0, 350, 0x46ec6c5bL), // ostream::operator<<
            new LibraryRoot(0x1d810, 16, 0x8972d39fL), // basic_ios::basic_ios
            new LibraryRoot(0x1d8d0, 15, 0xc515b795L), // ~basic_istream
            new LibraryRoot(0x1d910, 16, 0x9ff6be74L), // ios_base::ios_base
            new LibraryRoot(0x1ebf0, 141, 0xf8bd06c4L), // istream::get
            new LibraryRoot(0x1f2f0, 379, 0x04898bf6L), // basic_filebuf::basic_filebuf
            new LibraryRoot(0x1f470, 169, 0x140c75b6L), // basic_filebuf::open
            new LibraryRoot(0x20260, 445, 0x9a0cb69dL), // operator<<(ostream&, const char*)
            new LibraryRoot(0x20d60, 61, 0x573dc044L), // ~basic_string
        },
        new long[] {0x33f0, 0x3400, 0x7b50},
        rva -> rva < 0x12310 || (rva >= 0x18840 && rva < 0x24564));

    private String servicesClass(Function function) throws Exception {
        long offset = offset(function);
        if (offset >= 0x24510 && offset < 0x24564) {
            return importJump(function, 0x3a000, 0x3a18c);
        }
        checkStart(0x12310, "ff742404e8");
        checkStart(0x18840, "6aff68");
        checkStart(0x24564, "b8????????e8");
        if (isLibrary(function, SERVICES_LIBRARY)) {
            return "crt";
        }
        return libraryClass(function, SERVICES_LIBRARY.engine().test(offset));
    }

    private void writeLedger(Path output, Map<Address, Function> functions) throws Exception {
        String module = currentProgram.getName();
        // Caches belong to one program.
        ehEntries = null;
        sehFilters = null;
        library = null;
        ledgerFunctions = functions;
        if (!module.equals("Ngi32.dll") && !module.equals("Joystick.dll")
                && !module.equals("Net.dll")) {
            scanExceptionTables(functions);
        }
        StringBuilder tsv = new StringBuilder("rva\tsize\tname\tclass\tstatus\trust\n");
        for (Function function : functions.values()) {
            String name = function.getName();
            if (name.indexOf('\t') >= 0 || name.indexOf('\r') >= 0 || name.indexOf('\n') >= 0) {
                throw new IllegalStateException("Function name cannot be written to TSV at "
                    + function.getEntryPoint());
            }
            tsv.append(rva(function.getEntryPoint())).append('\t')
                .append(function.getBody().getNumAddresses()).append('\t')
                .append(name).append('\t');
            String kind = switch (module) {
                case "Ngi32.dll" -> ngiClass(function);
                case "Joystick.dll" -> joystickClass(function);
                case "Net.dll" -> netClass(function);
                case "ai.dll" -> aiClass(function);
                case "AniMesh.dll" -> aniMeshClass(function);
                case "ArealMap.dll" -> arealMapClass(function);
                case "Behavior.dll" -> behaviorClass(function);
                case "Control.dll" -> controlClass(function);
                case "Effect.dll" -> effectClass(function);
                case "MisLoad.dll" -> misLoadClass(function);
                case "Terrain.dll" -> terrainClass(function);
                case "Wizard.dll" -> wizardClass(function);
                case "World3D.dll" -> world3dClass(function);
                case "iron3d.dll" -> iron3dClass(function);
                case "iron_3d.exe" -> iron3dExeClass(function);
                case "services.dll" -> servicesClass(function);
                default -> throw new IllegalStateException(module);
            };
            tsv.append(kind).append('\t').append("none\t-\n");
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
