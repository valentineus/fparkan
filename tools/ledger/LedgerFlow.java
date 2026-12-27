// Export control-flow metadata after ExportLedger has repaired the GOG code boundaries.
// @category FParkan
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardOpenOption;
import java.security.MessageDigest;
import java.util.HexFormat;

import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.listing.Instruction;
import ghidra.program.model.mem.MemoryBlock;

public class LedgerFlow extends GhidraScript {
    private Address base;
    private MemoryBlock text;

    private String key(Address a) {
        if (a == null || !a.getAddressSpace().equals(base.getAddressSpace())) {
            return "-";
        }
        return Long.toHexString(a.subtract(base));
    }

    private void edge(StringBuilder output, Address from, Address to, String type) {
        if (to != null && text.contains(to)) {
            output.append(key(from)).append('\t').append(key(to)).append('\t')
                .append(type).append('\n');
        }
    }

    private String save(Path file, StringBuilder data) throws Exception {
        Files.writeString(file, data, StandardOpenOption.CREATE_NEW);
        var digest = MessageDigest.getInstance("SHA-256");
        return HexFormat.of().formatHex(digest.digest(Files.readAllBytes(file)));
    }

    @Override
    public void run() throws Exception {
        var dir = Path.of(getScriptArgs()[0]);
        Files.createDirectories(dir);
        var module = currentProgram.getName();
        base = currentProgram.getImageBase();
        text = currentProgram.getMemory().getBlock(".text");
        var listing = currentProgram.getListing();
        var bodies = new StringBuilder("entry\tstart\tend\n");
        var edges = new StringBuilder("src\tdst\tkind\n");
        var sites = new StringBuilder("site\tlength\tkind\tfall\tdynamic\tresolved\n");
        var iter = listing.getFunctions(true);
        while (iter.hasNext()) {
            monitor.checkCancelled();
            var f = iter.next();
            if (!text.contains(f.getEntryPoint())) {
                continue;
            }
            for (var part : f.getBody().getAddressRanges()) {
                bodies.append(key(f.getEntryPoint())).append('\t')
                    .append(key(part.getMinAddress())).append('\t')
                    .append(key(part.getMaxAddress())).append('\n');
            }
        }
        var insns = listing.getInstructions(text.getStart(), true);
        while (insns.hasNext()) {
            Instruction ins = insns.next();
            var here = ins.getAddress();
            if (!text.contains(here)) {
                break;
            }
            monitor.checkCancelled();
            var flow = ins.getFlowType();
            var next = ins.getFallThrough();
            var flows = ins.getFlows();
            sites.append(key(here)).append('\t').append(ins.getLength()).append('\t')
                .append(ins.getMnemonicString()).append('\t').append(key(next)).append('\t')
                .append(flow.isComputed() ? 1 : 0).append('\t').append(flows.length).append('\n');
            for (var dst : flows) {
                edge(edges, here, dst, "flow");
            }
            for (var dst : ins.getDefaultFlows()) {
                edge(edges, here, dst, "default");
            }
            if (ins.getDefaultFallThrough() != null && !ins.getDefaultFallThrough().equals(next)) {
                edge(edges, here, ins.getDefaultFallThrough(), "original-fall");
            }
        }
        var refs = currentProgram.getReferenceManager();
        var it = refs.getReferenceDestinationIterator(text.getStart(), true);
        while (it.hasNext()) {
            monitor.checkCancelled();
            var to = it.next();
            if (!text.contains(to)) {
                break;
            }
            for (var ref : refs.getReferencesTo(to)) {
                edge(edges, ref.getFromAddress(), to, "ref-" + ref.getReferenceType());
            }
        }
        var roots = currentProgram.getSymbolTable().getExternalEntryPointIterator();
        while (roots.hasNext()) {
            edge(edges, null, roots.next(), "root");
        }
        var hashes = String.join("\n", currentProgram.getExecutableSHA256(),
            save(dir.resolve(module + ".bodies"), bodies),
            save(dir.resolve(module + ".edges"), edges),
            save(dir.resolve(module + ".sites"), sites));
        Files.writeString(dir.resolve(module + ".sha256"), hashes + "\n", StandardOpenOption.CREATE_NEW);
        println("LedgerFlow finished " + module);
    }
}
