#include <BRepMesh_IncrementalMesh.hxx>
#include <BRep_Tool.hxx>
#include <Poly_Triangulation.hxx>
#include <STEPCAFControl_Reader.hxx>
#include <TColStd_IndexedDataMapOfStringString.hxx>
#include <TDF_ChildIterator.hxx>
#include <TDF_Label.hxx>
#include <TDF_LabelSequence.hxx>
#include <TDataStd_Name.hxx>
#include <TDocStd_Document.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <XCAFApp_Application.hxx>
#include <XCAFDoc_DocumentTool.hxx>
#include <XCAFDoc_ShapeTool.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include <cstdint>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <limits>
#include <string>
#include <vector>

namespace {

struct RawNode {
    uint32_t id = 0;
    bool has_part = false;
    uint32_t part_id = 0;
    std::string name;
    std::vector<RawNode> children;
};

struct RawPart {
    uint32_t id = 0;
    std::string name;
    float center[3] = {0.0f, 0.0f, 0.0f};
};

struct RawVertex {
    float pos[3];
    float norm[3];
    uint32_t part_id;
};

struct ExtractState {
    uint32_t next_node_id = 1;
    uint32_t next_part_id = 1;
    std::vector<RawPart> parts;
    std::vector<RawVertex> vertices;
    std::vector<uint32_t> indices;
};

std::string get_label_name(const TDF_Label& label, const std::string& fallback) {
    Handle(TDataStd_Name) name_attr;
    if (label.FindAttribute(TDataStd_Name::GetID(), name_attr)) {
        TCollection_AsciiString ascii(name_attr->Get());
        if (ascii.Length() > 0) {
            return ascii.ToCString();
        }
    }
    return fallback;
}

void tessellate_shape(const TopoDS_Shape& shape, uint32_t part_id, const std::string& name, ExtractState& state) {
    BRepMesh_IncrementalMesh mesher(shape, 0.1, Standard_False, 0.2, Standard_True);
    mesher.Perform();

    gp_Pnt min_p(std::numeric_limits<double>::max(), std::numeric_limits<double>::max(), std::numeric_limits<double>::max());
    gp_Pnt max_p(-std::numeric_limits<double>::max(), -std::numeric_limits<double>::max(), -std::numeric_limits<double>::max());
    bool any_vertex = false;

    for (TopExp_Explorer exp(shape, TopAbs_FACE); exp.More(); exp.Next()) {
        const TopoDS_Face& face = TopoDS::Face(exp.Current());
        TopLoc_Location loc;
        Handle(Poly_Triangulation) tri = BRep_Tool::Triangulation(face, loc);
        if (tri.IsNull() || tri->NbTriangles() == 0) {
            continue;
        }

        const gp_Trsf trsf = loc.Transformation();
        const bool reversed = (face.Orientation() == TopAbs_REVERSED);
        const uint32_t base_idx = static_cast<uint32_t>(state.vertices.size());

        for (Standard_Integer i = 1; i <= tri->NbNodes(); ++i) {
            gp_Pnt p = tri->Node(i).Transformed(trsf);
            gp_Dir n(0.0, 1.0, 0.0);
            if (tri->HasNormals()) {
                n = tri->Normal(i).Transformed(trsf);
                if (reversed) {
                    n.Reverse();
                }
            }

            min_p.SetX(std::min(min_p.X(), p.X()));
            min_p.SetY(std::min(min_p.Y(), p.Y()));
            min_p.SetZ(std::min(min_p.Z(), p.Z()));
            max_p.SetX(std::max(max_p.X(), p.X()));
            max_p.SetY(std::max(max_p.Y(), p.Y()));
            max_p.SetZ(std::max(max_p.Z(), p.Z()));
            any_vertex = true;

            RawVertex v{};
            v.pos[0] = static_cast<float>(p.X());
            v.pos[1] = static_cast<float>(p.Y());
            v.pos[2] = static_cast<float>(p.Z());
            v.norm[0] = static_cast<float>(n.X());
            v.norm[1] = static_cast<float>(n.Y());
            v.norm[2] = static_cast<float>(n.Z());
            v.part_id = part_id;
            state.vertices.push_back(v);
        }

        for (Standard_Integer t = 1; t <= tri->NbTriangles(); ++t) {
            Standard_Integer n1, n2, n3;
            tri->Triangle(t).Get(n1, n2, n3);
            uint32_t i0 = base_idx + static_cast<uint32_t>(n1 - 1);
            uint32_t i1 = base_idx + static_cast<uint32_t>(n2 - 1);
            uint32_t i2 = base_idx + static_cast<uint32_t>(n3 - 1);
            if (reversed) {
                state.indices.push_back(i0);
                state.indices.push_back(i2);
                state.indices.push_back(i1);
            } else {
                state.indices.push_back(i0);
                state.indices.push_back(i1);
                state.indices.push_back(i2);
            }
        }
    }

    RawPart part{};
    part.id = part_id;
    part.name = name;
    if (any_vertex) {
        part.center[0] = static_cast<float>((min_p.X() + max_p.X()) * 0.5);
        part.center[1] = static_cast<float>((min_p.Y() + max_p.Y()) * 0.5);
        part.center[2] = static_cast<float>((min_p.Z() + max_p.Z()) * 0.5);
    }
    state.parts.push_back(part);
}

RawNode traverse_label(
    const Handle(XCAFDoc_ShapeTool)& shape_tool,
    const TDF_Label& label,
    const TopLoc_Location& parent_loc,
    ExtractState& state) {
    RawNode node{};
    node.id = state.next_node_id++;
    node.name = get_label_name(label, "Part_" + std::to_string(node.id));

    TDF_Label ref_label = label;
    if (shape_tool->IsReference(label)) {
        shape_tool->GetReferredShape(label, ref_label);
        if (node.name.rfind("Part_", 0) == 0) {
            node.name = get_label_name(ref_label, node.name);
        }
    }

    TopLoc_Location local_loc = shape_tool->GetLocation(label);
    TopLoc_Location world_loc = parent_loc * local_loc;

    if (shape_tool->IsAssembly(ref_label)) {
        TDF_LabelSequence comps;
        shape_tool->GetComponents(ref_label, comps);
        for (Standard_Integer i = 1; i <= comps.Length(); ++i) {
            node.children.push_back(traverse_label(shape_tool, comps.Value(i), world_loc, state));
        }
    } else {
        TopoDS_Shape shape;
        if (shape_tool->GetShape(ref_label, shape) && !shape.IsNull()) {
            shape.Location(world_loc * shape.Location());
            uint32_t pid = state.next_part_id++;
            node.has_part = true;
            node.part_id = pid;
            tessellate_shape(shape, pid, node.name, state);
        }
    }
    return node;
}

template <typename T>
void write_pod(std::ofstream& out, const T& val) {
    out.write(reinterpret_cast<const char*>(&val), sizeof(T));
}

void write_string(std::ofstream& out, const std::string& s) {
    uint32_t len = static_cast<uint32_t>(s.size());
    write_pod(out, len);
    if (len > 0) {
        out.write(s.data(), len);
    }
}

void write_node(std::ofstream& out, const RawNode& node) {
    write_pod(out, node.id);
    uint8_t has_part = node.has_part ? 1 : 0;
    write_pod(out, has_part);
    write_pod(out, node.part_id);
    write_string(out, node.name);
    uint32_t child_count = static_cast<uint32_t>(node.children.size());
    write_pod(out, child_count);
    for (const auto& child : node.children) {
        write_node(out, child);
    }
}

}  // namespace

#ifdef _WIN32
int wmain(int argc, wchar_t* argv[]) {
    if (argc != 3) {
        std::cerr << "Usage: occt-extract.exe <input.step> <output.occtraw>\n";
        return 1;
    }
    const std::string input_utf8 = std::filesystem::path(argv[1]).u8string();
    const std::filesystem::path output_path(argv[2]);
#else
int main(int argc, char* argv[]) {
    if (argc != 3) {
        std::cerr << "Usage: occt-extract.exe <input.step> <output.occtraw>\n";
        return 1;
    }
    const std::string input_utf8 = argv[1];
    const std::filesystem::path output_path(argv[2]);
#endif

    Handle(XCAFApp_Application) app = XCAFApp_Application::GetApplication();
    Handle(TDocStd_Document) doc;
    app->NewDocument("MDTV-XCAF", doc);

    STEPCAFControl_Reader reader;
    reader.SetNameMode(Standard_True);
    if (reader.ReadFile(input_utf8.c_str()) != IFSelect_RetDone) {
        std::cerr << "Failed to read STEP file: " << input_utf8 << "\n";
        return 2;
    }
    if (!reader.Transfer(doc)) {
        std::cerr << "Failed to transfer STEP document\n";
        return 3;
    }

    Handle(XCAFDoc_ShapeTool) shape_tool = XCAFDoc_DocumentTool::ShapeTool(doc->Main());
    TDF_LabelSequence roots;
    shape_tool->GetFreeShapes(roots);

    ExtractState state;
    RawNode root{};
    if (roots.Length() == 1) {
        root = traverse_label(shape_tool, roots.Value(1), TopLoc_Location(), state);
    } else {
        root.id = state.next_node_id++;
        root.name = "Assembly";
        for (Standard_Integer i = 1; i <= roots.Length(); ++i) {
            root.children.push_back(traverse_label(shape_tool, roots.Value(i), TopLoc_Location(), state));
        }
    }

    std::ofstream out(output_path, std::ios::binary);
    if (!out) {
        std::cerr << "Failed to open output file: " << output_path.string() << "\n";
        return 4;
    }

    const char magic[8] = {'O', 'C', 'C', 'T', 'R', 'A', 'W', '1'};
    out.write(magic, 8);
    write_node(out, root);

    uint32_t part_count = static_cast<uint32_t>(state.parts.size());
    write_pod(out, part_count);
    for (const auto& p : state.parts) {
        write_pod(out, p.id);
        write_string(out, p.name);
        out.write(reinterpret_cast<const char*>(p.center), sizeof(p.center));
    }

    uint32_t vert_count = static_cast<uint32_t>(state.vertices.size());
    write_pod(out, vert_count);
    if (!state.vertices.empty()) {
        out.write(reinterpret_cast<const char*>(state.vertices.data()), state.vertices.size() * sizeof(RawVertex));
    }

    uint32_t idx_count = static_cast<uint32_t>(state.indices.size());
    write_pod(out, idx_count);
    if (!state.indices.empty()) {
        out.write(reinterpret_cast<const char*>(state.indices.data()), state.indices.size() * sizeof(uint32_t));
    }

    return 0;
}
