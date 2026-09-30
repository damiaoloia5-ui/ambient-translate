"""Graph surgery: replace ONNX IsNaN nodes with Not(Equal(x, x)).

IsNaN(x) is true iff x != x. Equal(x, x) is true iff x is NOT NaN —
the INVERSE — so a bare Equal replacement inverts every NaN-guard
(Where(isnan, 0, x) would zero all healthy values, which is exactly
the bug the first attempt produced). The correct equivalent is
Not(Equal(x, x)). MindSpore Lite's ONNX parser lacks IsNaN; Equal and
Not are both supported.

Usage: python <in.onnx> <out.onnx>  (external .onnx.data must sit
beside the input; the output reuses the same external data.)
"""
import sys

import onnx


def main() -> int:
    src, dst = sys.argv[1], sys.argv[2]
    m = onnx.load(src, load_external_data=False)
    graph = m.graph
    replaced = 0
    new_nodes = []
    for node in list(graph.node):
        if node.op_type != "IsNaN":
            new_nodes.append(node)
            continue
        x = node.input[0]
        out = node.output[0]
        eq = onnx.NodeProto()
        eq.CopyFrom(node)
        eq.op_type = "Equal"
        del eq.input[:]
        eq.input.append(x)
        eq.input.append(x)
        eq_out = f"{out}__eq"
        del eq.output[:]
        eq.output.append(eq_out)
        notn = onnx.NodeProto()
        notn.CopyFrom(node)
        notn.op_type = "Not"
        del notn.input[:]
        notn.input.append(eq_out)
        del notn.output[:]
        notn.output.append(out)
        new_nodes.append(eq)
        new_nodes.append(notn)
        replaced += 1
    del graph.node[:]
    graph.node.extend(new_nodes)
    onnx.checker.check_model(m, full_check=False)
    onnx.save(m, dst)
    print(f"replaced {replaced} IsNaN -> Not(Equal); saved {dst}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
