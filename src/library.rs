//! The open object library: every model is a glTF 2.0 file (`.gltf`, the standard
//! 3D exchange format read by Blender, 3D viewers, game engines…).
//!
//! In the file, each articulation is a node without a mesh (its position is the
//! pivot) and each volume is a node showing the shared "Sphère" or "Cube" mesh,
//! placed, turned and scaled under its articulation. Croquade's own settings
//! (face, jaw, default pose…) ride along in the `extras` fields, which other
//! programs keep or ignore. Any other mesh is read back as an ellipsoid (or a
//! block, if its name says "cube"/"box"/"bloc") filling its bounding box.

use crate::obj3d::{
    self, add, diag, mm, mul, mv, normalize, orthonormalize, sub, transpose, Aff, BoneDef, Decal, EyeShape,
    Object3D, PartDef, Prim, Template, M3, V3,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const MY_CATEGORY: &str = "Mes objets";

pub fn dir() -> PathBuf {
    // The checks never touch the person's own models.
    if cfg!(test) {
        return Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-home/Bibliothèque");
    }
    crate::model::projects_dir().join("Bibliothèque")
}
/// The checks that write models do it one at a time.
#[cfg(test)]
pub static SHELF: std::sync::Mutex<()> = std::sync::Mutex::new(());

// ---------------------------------------------------------------- writing

/// Rotation matrix → quaternion [x, y, z, w].
fn quat(m: &M3) -> [f32; 4] {
    let tr = m[0][0] + m[1][1] + m[2][2];
    let q = if tr > 0.0 {
        let s = (tr + 1.0).sqrt() * 2.0;
        [(m[2][1] - m[1][2]) / s, (m[0][2] - m[2][0]) / s, (m[1][0] - m[0][1]) / s, 0.25 * s]
    } else if m[0][0] > m[1][1] && m[0][0] > m[2][2] {
        let s = (1.0 + m[0][0] - m[1][1] - m[2][2]).sqrt() * 2.0;
        [0.25 * s, (m[0][1] + m[1][0]) / s, (m[0][2] + m[2][0]) / s, (m[2][1] - m[1][2]) / s]
    } else if m[1][1] > m[2][2] {
        let s = (1.0 + m[1][1] - m[0][0] - m[2][2]).sqrt() * 2.0;
        [(m[0][1] + m[1][0]) / s, 0.25 * s, (m[1][2] + m[2][1]) / s, (m[0][2] - m[2][0]) / s]
    } else {
        let s = (1.0 + m[2][2] - m[0][0] - m[1][1]).sqrt() * 2.0;
        [(m[0][2] + m[2][0]) / s, (m[1][2] + m[2][1]) / s, 0.25 * s, (m[1][0] - m[0][1]) / s]
    };
    let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt().max(1e-9);
    [q[0] / n, q[1] / n, q[2] / n, q[3] / n]
}

fn quat_to_m(q: [f32; 4]) -> M3 {
    let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt().max(1e-9);
    let [x, y, z, w] = [q[0] / n, q[1] / n, q[2] / n, q[3] / n];
    [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
    ]
}

fn det(m: &M3) -> f32 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

/// A proper rotation (the shapes are symmetric, so a mirror can be dropped).
fn proper(m: M3) -> M3 {
    if det(&m) < 0.0 {
        let mut r = m;
        for row in &mut r {
            row[0] = -row[0];
        }
        r
    } else {
        m
    }
}

pub fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        s.push(T[(n >> 18) as usize & 63] as char);
        s.push(T[(n >> 12) as usize & 63] as char);
        s.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        s.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    s
}

/// Unit sphere and cube ([-1, 1]³) as triangle meshes: (positions, normals, indices).
fn unit_meshes() -> [(Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<u16>); 2] {
    let (nlat, nlon) = (12usize, 20usize);
    let mut sp = Vec::new();
    for i in 0..=nlat {
        let th = std::f32::consts::PI * i as f32 / nlat as f32;
        for j in 0..=nlon {
            let ph = std::f32::consts::TAU * j as f32 / nlon as f32;
            sp.push([th.sin() * ph.cos(), th.cos(), th.sin() * ph.sin()]);
        }
    }
    let mut si = Vec::new();
    for i in 0..nlat {
        for j in 0..nlon {
            let a = (i * (nlon + 1) + j) as u16;
            let b = a + nlon as u16 + 1;
            si.extend([a, a + 1, b, a + 1, b + 1, b]);
        }
    }
    let mut cp = Vec::new();
    let mut cn = Vec::new();
    let mut ci = Vec::new();
    for axis in 0..3 {
        for sign in [-1.0f32, 1.0] {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            let base = cp.len() as u16;
            for (du, dv) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let mut p = [0.0; 3];
                p[axis] = sign;
                p[u] = du;
                p[v] = dv;
                cp.push(p);
                let mut n = [0.0; 3];
                n[axis] = sign;
                cn.push(n);
            }
            if sign > 0.0 {
                ci.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
            } else {
                ci.extend([base, base + 2, base + 1, base, base + 3, base + 2]);
            }
        }
    }
    [(sp.clone(), sp, si), (cp, cn, ci)]
}

fn v3(v: V3) -> Value {
    json!([v[0], v[1], v[2]])
}

/// A model as a glTF 2.0 document.
pub fn to_gltf(t: &Template) -> Value {
    // shared meshes, in one embedded buffer
    let mut buf: Vec<u8> = Vec::new();
    let mut views = Vec::new();
    let mut accessors = Vec::new();
    for (pos, nrm, idx) in unit_meshes() {
        for (data, n) in [(&pos, pos.len()), (&nrm, nrm.len())] {
            let off = buf.len();
            for p in data.iter() {
                for c in p {
                    buf.extend(c.to_le_bytes());
                }
            }
            views.push(json!({"buffer": 0, "byteOffset": off, "byteLength": n * 12, "target": 34962}));
            let mut acc = json!({"bufferView": views.len() - 1, "componentType": 5126, "count": n, "type": "VEC3"});
            if std::ptr::eq(data, &pos) {
                acc["min"] = json!([-1.0, -1.0, -1.0]);
                acc["max"] = json!([1.0, 1.0, 1.0]);
            }
            accessors.push(acc);
        }
        let off = buf.len();
        for i in &idx {
            buf.extend(i.to_le_bytes());
        }
        views.push(json!({"buffer": 0, "byteOffset": off, "byteLength": idx.len() * 2, "target": 34963}));
        accessors.push(json!({"bufferView": views.len() - 1, "componentType": 5123, "count": idx.len(), "type": "SCALAR"}));
        while buf.len() % 4 != 0 {
            buf.push(0);
        }
    }
    let meshes = json!([
        {"name": "Sphère", "primitives": [{"attributes": {"POSITION": 0, "NORMAL": 1}, "indices": 2, "material": 0}],
         "extras": {"croquade_prim": "ellipsoide"}},
        {"name": "Cube", "primitives": [{"attributes": {"POSITION": 3, "NORMAL": 4}, "indices": 5, "material": 0}],
         "extras": {"croquade_prim": "bloc"}},
    ]);

    let nb = t.bones.len();
    let mut nodes: Vec<Value> = Vec::new();
    for (i, b) in t.bones.iter().enumerate() {
        let parent_pivot = b.parent.map(|p| t.bones[p].pivot).unwrap_or([0.0; 3]);
        let mut children: Vec<usize> = t.bones.iter().enumerate().filter(|(_, c)| c.parent == Some(i)).map(|(k, _)| k).collect();
        children.extend(t.parts.iter().enumerate().filter(|(_, p)| p.bone == i).map(|(k, _)| nb + k));
        let mut n = json!({
            "name": b.name,
            "translation": v3(sub(b.pivot, parent_pivot)),
            "extras": {"croquade_bone": i},
        });
        if !children.is_empty() {
            n["children"] = json!(children);
        }
        nodes.push(n);
    }
    for (k, p) in t.parts.iter().enumerate() {
        let pivot = t.bones.get(p.bone).map(|b| b.pivot).unwrap_or([0.0; 3]);
        let meta = json!({"index": k});
        let name = format!("{} · {}", t.bones.get(p.bone).map(|b| b.name).unwrap_or("?"), k + 1);
        nodes.push(json!({
            "name": name,
            "mesh": if p.prim == Prim::Box { 1 } else { 0 },
            "translation": v3(sub(p.center, pivot)),
            "rotation": quat(&proper(p.rot)),
            "scale": v3(p.radii),
            "extras": {"croquade_part": meta},
        }));
    }
    let decal = |d: &Option<Decal>| d.map(|d| json!({"part": d.part, "avant": v3(d.fwd), "haut": v3(d.up)}));
    let meta = json!({
        "format": 1,
        "personnage": &t.character,
        "id": t.id,
        "nom": t.name,
        "categorie": t.category,
        "yeux_forme": if t.eye_shape == EyeShape::Almond { "amande" } else { "ronds" },
        "sourcils": t.brows,
        "yeux": decal(&t.eyes),
        "bouche": decal(&t.mouth),
        "machoire": t.jaw.map(|j| t.bones[j].name),
        "orientation": v3(t.default_rot),
        "taille": t.default_size,
        "visage": serde_json::to_value(t.default_face).unwrap_or(Value::Null),
    });
    json!({
        "asset": {"version": "2.0", "generator": "Croquade",
                  "extras": {"note": "Modèle d'objet Croquade : chaque nœud sans maillage est une articulation, chaque sphère ou cube est un volume."}},
        "scene": 0,
        "scenes": [{"name": t.name, "nodes": [0], "extras": {"croquade": meta}}],
        "nodes": nodes,
        "meshes": meshes,
        "materials": [{"name": "Volume", "pbrMetallicRoughness": {"baseColorFactor": [0.85, 0.83, 0.8, 1.0], "metallicFactor": 0.0, "roughnessFactor": 0.8}}],
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{"byteLength": buf.len(), "uri": format!("data:application/octet-stream;base64,{}", b64(&buf))}],
    })
}

// ---------------------------------------------------------------- reading

fn leak(s: &str) -> &'static str {
    Box::leak(s.to_string().into_boxed_str())
}

fn f(v: &Value) -> Option<f32> {
    v.as_f64().map(|x| x as f32)
}

fn read_v3(v: &Value) -> Option<V3> {
    let a = v.as_array()?;
    Some([f(a.first()?)?, f(a.get(1)?)?, f(a.get(2)?)?])
}

fn local_of(n: &Value) -> Aff {
    if let Some(m) = n.get("matrix").and_then(|m| m.as_array()) {
        let a: Vec<f32> = m.iter().filter_map(f).collect();
        if a.len() == 16 {
            // column-major 4×4
            return Aff {
                m: [[a[0], a[4], a[8]], [a[1], a[5], a[9]], [a[2], a[6], a[10]]],
                t: [a[12], a[13], a[14]],
            };
        }
    }
    let t = n.get("translation").and_then(read_v3).unwrap_or([0.0; 3]);
    let s = n.get("scale").and_then(read_v3).unwrap_or([1.0; 3]);
    let r = n
        .get("rotation")
        .and_then(|q| q.as_array())
        .and_then(|q| {
            let q: Vec<f32> = q.iter().filter_map(f).collect();
            (q.len() == 4).then(|| [q[0], q[1], q[2], q[3]])
        })
        .unwrap_or([0.0, 0.0, 0.0, 1.0]);
    Aff {
        m: mm(&quat_to_m(r), &diag(s)),
        t,
    }
}

/// Splits a linear map into a rotation and three half sizes.
fn decompose(m: &M3) -> (M3, V3) {
    let t = transpose(m);
    let r = [obj3d::len(t[0]), obj3d::len(t[1]), obj3d::len(t[2])].map(|x| x.max(1e-5));
    let rot = mm(m, &diag([1.0 / r[0], 1.0 / r[1], 1.0 / r[2]]));
    (proper(orthonormalize(&proper(rot))), r)
}

struct RawBone {
    orig: Option<usize>,
    name: String,
    parent: Option<usize>,
    pivot: V3,
    order: usize,
}

struct RawPart {
    orig: Option<usize>,
    bone: usize,
    prim: Prim,
    aff: Aff,
    order: usize,
}

/// The app's earlier names: files they saved are read too.
const FORMER_NAMES: [&str; 2] = ["croquade", "animatronome"];

/// One of our `extras`.
fn extra<'a>(n: &'a Value, key: &str) -> Option<&'a Value> {
    std::iter::once("croquade")
        .chain(FORMER_NAMES)
        .find_map(|app| n.pointer(&format!("/extras/{app}_{key}")))
}

/// Reads a glTF document back into a model. `fallback_id` names files without Croquade data.
pub fn from_gltf(doc: &Value, fallback_id: &str) -> Result<Template, String> {
    let nodes = doc.get("nodes").and_then(|n| n.as_array()).ok_or("pas de nœuds dans le fichier")?;
    let meshes = doc.get("meshes").and_then(|m| m.as_array()).cloned().unwrap_or_default();
    let accessors = doc.get("accessors").and_then(|a| a.as_array()).cloned().unwrap_or_default();
    // each mesh: kind and bounding box
    let mesh_info: Vec<(Prim, V3, V3)> = meshes
        .iter()
        .map(|m| {
            let name = m.get("name").and_then(|n| n.as_str()).unwrap_or("").to_lowercase();
            let tag = extra(m, "prim").and_then(|p| p.as_str()).unwrap_or("");
            let boxy = tag == "bloc" || (tag.is_empty() && ["cube", "box", "boîte", "boite", "bloc"].iter().any(|k| name.contains(k)));
            let mut lo = [f32::MAX; 3];
            let mut hi = [f32::MIN; 3];
            for p in m.get("primitives").and_then(|p| p.as_array()).into_iter().flatten() {
                if let Some(acc) = p.pointer("/attributes/POSITION").and_then(|i| i.as_u64()).and_then(|i| accessors.get(i as usize)) {
                    if let (Some(a), Some(b)) = (acc.get("min").and_then(read_v3), acc.get("max").and_then(read_v3)) {
                        for k in 0..3 {
                            lo[k] = lo[k].min(a[k]);
                            hi[k] = hi[k].max(b[k]);
                        }
                    }
                }
            }
            if lo[0] > hi[0] {
                lo = [-1.0; 3];
                hi = [1.0; 3];
            }
            (if boxy { Prim::Box } else { Prim::Ell }, mul(add(lo, hi), 0.5), mul(sub(hi, lo), 0.5))
        })
        .collect();
    let scene_idx = doc.get("scene").and_then(|s| s.as_u64()).unwrap_or(0) as usize;
    let scene = doc.get("scenes").and_then(|s| s.as_array()).and_then(|s| s.get(scene_idx));
    let roots: Vec<usize> = match scene.and_then(|s| s.get("nodes")).and_then(|n| n.as_array()) {
        Some(r) => r.iter().filter_map(|x| x.as_u64()).map(|x| x as usize).collect(),
        None => {
            let mut child = vec![false; nodes.len()];
            for n in nodes {
                for c in n.get("children").and_then(|c| c.as_array()).into_iter().flatten() {
                    if let Some(c) = c.as_u64() {
                        if let Some(x) = child.get_mut(c as usize) {
                            *x = true;
                        }
                    }
                }
            }
            (0..nodes.len()).filter(|&i| !child[i]).collect()
        }
    };
    let meta = scene.and_then(|s| std::iter::once("croquade").chain(FORMER_NAMES).find_map(|app| s.pointer(&format!("/extras/{app}")))).cloned().unwrap_or(Value::Null);

    let mut bones: Vec<RawBone> = Vec::new();
    let mut parts: Vec<RawPart> = Vec::new();
    let mut order = 0usize;
    // depth-first walk: (node, world transform of its parent, current bone)
    let mut stack: Vec<(usize, Aff, Option<usize>, usize)> = roots.iter().rev().map(|&r| (r, Aff::id(), None, 0)).collect();
    while let Some((ni, parent_w, bone, depth)) = stack.pop() {
        let Some(n) = nodes.get(ni) else { continue };
        if depth > 64 {
            continue;
        }
        let w = parent_w.then(&local_of(n));
        let mesh = n.get("mesh").and_then(|m| m.as_u64()).map(|m| m as usize);
        let is_bone = extra(n, "bone").is_some() || mesh.is_none();
        let mut here = bone;
        order += 1;
        if is_bone {
            bones.push(RawBone {
                orig: extra(n, "bone").and_then(|b| b.as_u64()).map(|b| b as usize),
                name: n.get("name").and_then(|s| s.as_str()).unwrap_or("Articulation").to_string(),
                parent: bone,
                pivot: w.t,
                order,
            });
            here = Some(bones.len() - 1);
        }
        if let Some((prim, c, h)) = mesh.and_then(|m| mesh_info.get(m)).copied() {
            let b = match here {
                Some(b) => b,
                None => {
                    // a model without articulations: one at the origin
                    bones.push(RawBone {
                        orig: Some(0),
                        name: "Objet".into(),
                        parent: None,
                        pivot: [0.0; 3],
                        order: 0,
                    });
                    here = Some(bones.len() - 1);
                    bones.len() - 1
                }
            };
            let pm = extra(n, "part").cloned().unwrap_or(Value::Null);
            parts.push(RawPart {
                orig: pm.get("index").and_then(|i| i.as_u64()).map(|i| i as usize),
                bone: b,
                prim,
                aff: w.then(&Aff { m: diag(h), t: c }),
                order,
            });
        }
        for c in n.get("children").and_then(|c| c.as_array()).into_iter().flatten().rev() {
            if let Some(c) = c.as_u64() {
                stack.push((c as usize, w, here, depth + 1));
            }
        }
    }
    if bones.is_empty() || parts.is_empty() {
        return Err("aucun volume (sphère, cube ou maillage) dans le fichier".into());
    }
    // keep Croquade's numbering (saved poses refer to it); new pieces go after
    let key = |orig: Option<usize>, order: usize| (orig.is_none(), orig.unwrap_or(0), order);
    let mut border: Vec<usize> = (0..bones.len()).collect();
    border.sort_by_key(|&i| key(bones[i].orig, bones[i].order));
    let parents_first = |o: &[usize]| {
        let pos: HashMap<usize, usize> = o.iter().enumerate().map(|(k, &i)| (i, k)).collect();
        o.iter().enumerate().all(|(k, &i)| bones[i].parent.is_none_or(|p| pos[&p] < k)) && bones[o[0]].parent.is_none()
    };
    if !parents_first(&border) {
        border = (0..bones.len()).collect();
        border.sort_by_key(|&i| (bones[i].parent.is_some(), bones[i].order));
    }
    let bmap: HashMap<usize, usize> = border.iter().enumerate().map(|(k, &i)| (i, k)).collect();
    let mut porder: Vec<usize> = (0..parts.len()).collect();
    porder.sort_by_key(|&i| key(parts[i].orig, parts[i].order));
    let pmap: HashMap<usize, usize> = porder.iter().enumerate().filter_map(|(k, &i)| parts[i].orig.map(|o| (o, k))).collect();
    let map_part = |o: usize| pmap.get(&o).copied();

    let bone_defs: Vec<BoneDef> = border
        .iter()
        .map(|&i| {
            let b = &bones[i];
            BoneDef {
                name: leak(&b.name),
                parent: b.parent.map(|p| bmap[&p]),
                pivot: b.pivot,
            }
        })
        .collect();
    let part_defs: Vec<PartDef> = porder
        .iter()
        .map(|&i| {
            let p = &parts[i];
            let (rot, radii) = decompose(&p.aff.m);
            PartDef {
                bone: bmap[&p.bone],
                prim: p.prim,
                center: p.aff.t,
                radii,
                rot,
            }
        })
        .collect();
    let decal = |v: Option<&Value>| -> Option<Decal> {
        let v = v?;
        Some(Decal {
            part: map_part(v.get("part")?.as_u64()? as usize)?,
            fwd: normalize(read_v3(v.get("avant")?)?),
            up: normalize(read_v3(v.get("haut")?)?),
        })
    };
    let s = |k: &str| meta.get(k).and_then(|v| v.as_str());
    let name = s("nom").unwrap_or(fallback_id);
    let jaw = s("machoire").and_then(|j| bone_defs.iter().position(|b| b.name == j));
    let default_size = meta.get("taille").and_then(f).filter(|x| *x > 0.0).unwrap_or_else(|| obj3d::fit_size(&part_defs));
    Ok(Template {
        character: meta.get("personnage")
            .and_then(|v| serde_json::from_value::<Object3D>(v.clone()).ok())
            .filter(|o| !o.ink.is_empty() || obj3d::builtin_templates().iter().any(|b| b.id==o.template && b.is_studio())),
        id: leak(s("id").unwrap_or(fallback_id)),
        name: leak(name),
        category: leak(s("categorie").unwrap_or(MY_CATEGORY)),
        eyes: decal(meta.get("yeux")),
        eye_shape: if s("yeux_forme") == Some("amande") { EyeShape::Almond } else { EyeShape::Round },
        brows: meta.get("sourcils").and_then(|b| b.as_bool()).unwrap_or(false),
        mouth: decal(meta.get("bouche")),
        jaw,
        default_rot: meta.get("orientation").and_then(read_v3).unwrap_or([-0.55, 0.3, 0.0]),
        default_size,
        default_face: meta.get("visage").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default(),
        bones: bone_defs,
        parts: part_defs,
    })
}

// ---------------------------------------------------------------- the folder

/// Stable hash (FNV-1a), to tell untouched built-in files from edited ones.
fn fnv(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

const ORIGINS: &str = ".modeles-d-origine.json";

const README: &str = "Bibliothèque d'objets de Croquade\n\
=====================================\n\n\
Chaque objet est un fichier .gltf (glTF 2.0, le format standard d'échange 3D).\n\
On peut l'ouvrir et le modifier avec Blender (Fichier > Importer > glTF 2.0),\n\
un visualiseur 3D ou un éditeur de texte.\n\n\
Dans le fichier :\n\
- chaque nœud sans maillage est une articulation (sa position est le pivot) ;\n\
- chaque sphère ou cube placé sous une articulation est un volume de l'objet ;\n\
- tout autre maillage est lu comme un ovoïde (ou un bloc si son nom contient\n\
  « cube », « box » ou « bloc ») qui remplit sa boîte englobante.\n\n\
Pour créer un objet, copiez un fichier, changez « id » et « nom » dans\n\
scenes > extras > croquade (ou supprimez-les : le nom du fichier sert alors),\n\
puis cliquez « Recharger » dans la bibliothèque de Croquade.\n\
Les objets que vous supprimez dans l'appli sont rangés dans le dossier\n\
« Supprimés » : les films qui les utilisent les y retrouvent. Pour en récupérer un,\n\
remettez son fichier ici.\n\
Les fichiers des modèles livrés avec l'appli sont remis à jour tant que vous ne\n\
les avez pas modifiés.\n";

/// Writes the built-in models into the folder (new or untouched ones), then reads the folder.
pub fn init() -> Result<(usize, Vec<String>), String> {
    let d = dir();
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let origins_path = d.join(ORIGINS);
    let mut origins: HashMap<String, String> = std::fs::read_to_string(&origins_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    for t in obj3d::builtin_templates() {
        let text = serde_json::to_string_pretty(&to_gltf(t)).map_err(|e| e.to_string())?;
        let path = d.join(format!("{}.gltf", t.id));
        let write = match std::fs::read_to_string(&path) {
            Err(_) => true,
            Ok(old) => old != text && origins.get(t.id).is_some_and(|h| *h == fnv(&old)),
        };
        if write {
            std::fs::write(&path, &text).map_err(|e| e.to_string())?;
            origins.insert(t.id.to_string(), fnv(&text));
        }
    }
    let _ = std::fs::write(&origins_path, serde_json::to_string_pretty(&origins).unwrap_or_default());
    let readme = d.join("Lisez-moi.txt");
    if std::fs::read_to_string(&readme).ok().as_deref() != Some(README) {
        let _ = std::fs::write(readme, README);
    }
    Ok(reload())
}

/// Reads every .gltf of the folder; returns how many were read and the problems.
pub fn reload() -> (usize, Vec<String>) {
    // Removed ones first: a new object of the same name takes over.
    let mut list: Vec<Template> = gltf_files(&removed_dir()).iter().filter_map(|p| read_file(p).ok()).collect();
    for t in &mut list {
        t.category = obj3d::REMOVED;
    }
    let away = list.len();
    let mut errors = Vec::new();
    for p in gltf_files(&dir()) {
        match read_file(&p) {
            Ok(t) => list.push(t),
            Err(e) => errors.push(format!("{} : {e}", p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())),
        }
    }
    let n = list.len() - away;
    obj3d::set_loaded(list);
    (n, errors)
}

fn gltf_files(d: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(d)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("gltf")))
        .collect();
    v.sort();
    v
}

/// Where removed objects go: nothing the person made is lost, and films still find them.
pub fn removed_dir() -> PathBuf {
    dir().join("Supprimés")
}
/// An object taken off the shelf: its files, where they were and where they are.
pub struct Removed {
    pub name: String,
    moved: Vec<(PathBuf, PathBuf)>,
}
fn move_all(list: &[(PathBuf, PathBuf)]) -> std::io::Result<()> {
    for (i, (from, to)) in list.iter().enumerate() {
        let done = to.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::rename(from, to));
        if let Err(e) = done {
            // All of them or none.
            for (from, to) in &list[..i] {
                let _ = std::fs::rename(to, from);
            }
            return Err(e);
        }
    }
    Ok(())
}
/// Takes one of the person's objects off the shelf, with its reference pictures.
pub fn remove(t: &Template) -> Result<Removed, String> {
    if obj3d::builtin_templates().iter().any(|b| b.id == t.id) {
        return Err("Ce modèle est livré avec l’appli.".into());
    }
    let same = |p: &PathBuf| read_file(p).is_ok_and(|r| r.id == t.id);
    let file = Some(dir().join(format!("{}.gltf", t.id)))
        .filter(|p| p.exists() && same(p))
        .or_else(|| gltf_files(&dir()).into_iter().find(same))
        .ok_or_else(|| format!("Le fichier de « {} » est introuvable.", t.name))?;
    let stem = file.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let away = removed_dir();
    let free = (1..)
        .map(|k| if k == 1 { stem.clone() } else { format!("{stem} ({k})") })
        .find(|s| !away.join(format!("{s}.gltf")).exists())
        .unwrap();
    let mut moved = vec![(file, away.join(format!("{free}.gltf")))];
    for end in [".json", "-0.png", "-1.png"] {
        let from = dir().join("References").join(format!("{}{end}", t.id));
        if from.exists() {
            moved.push((from, away.join("References").join(format!("{free}{end}"))));
        }
    }
    move_all(&moved).map_err(|e| format!("« {} » n’a pas pu être supprimé : {e}", t.name))?;
    reload();
    Ok(Removed { name: t.name.to_string(), moved })
}
/// Puts it back.
pub fn restore(r: &Removed) -> Result<(), String> {
    if r.moved.iter().any(|m| m.0.exists()) {
        return Err(format!("Un autre objet s’appelle maintenant « {} » : renommez-le ou supprimez-le d’abord.", r.name));
    }
    let back: Vec<_> = r.moved.iter().map(|(a, b)| (b.clone(), a.clone())).collect();
    move_all(&back).map_err(|e| format!("« {} » n’a pas pu être rétabli : {e}", r.name))?;
    reload();
    Ok(())
}

fn read_file(p: &Path) -> Result<Template, String> {
    let text = std::fs::read_to_string(p).map_err(|e| e.to_string())?;
    let doc: Value = serde_json::from_str(&text).map_err(|e| format!("fichier illisible ({e})"))?;
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "objet".into());
    from_gltf(&doc, &stem)
}

/// The object as it is posed and deformed now, as a new model.
pub fn bake(o: &Object3D, id: &str, name: &str) -> Option<Template> {
    let t = o.template()?;
    let mut flat = o.clone();
    flat.face.mouth_open = 0.0;
    let skel = flat.skeleton(t);
    let s = diag(o.stretch.map(|x| x.max(0.05)));
    let at = |b: usize| -> Aff {
        let a = skel.get(b).copied().unwrap_or_else(Aff::id);
        Aff { m: mm(&s, &a.m), t: mv(&s, a.t) }
    };
    let bones = t
        .bones
        .iter()
        .enumerate()
        .map(|(i, b)| BoneDef {
            name: b.name,
            parent: b.parent,
            pivot: at(i).apply(b.pivot),
        })
        .collect();
    // the object's volumes as they are now (added and retouched ones too), removed ones left out
    let all = o.parts(t);
    let keep: Vec<usize> = (0..all.len()).filter(|&i| !all[i].1).collect();
    let parts = keep
        .iter()
        .map(|&i| {
            let p = &all[i].0;
            let a = at(p.bone);
            let (rot, radii) = decompose(&mm(&a.m, &mm(&p.rot, &diag(p.radii))));
            PartDef {
                bone: p.bone,
                prim: p.prim,
                center: a.apply(p.center),
                radii,
                rot,
            }
        })
        .collect();
    // eyes and mouth follow the head's turn
    let turn = |d: Option<Decal>| {
        d.and_then(|d| {
            let part = keep.iter().position(|&k| k == d.part)?;
            let b = t.parts.get(d.part).map(|p| p.bone).unwrap_or(0);
            let m = orthonormalize(&at(b).m);
            Some(Decal {
                part,
                fwd: normalize(mv(&m, d.fwd)),
                up: normalize(mv(&m, d.up)),
            })
        })
    };
    Some(Template {
        character: (t.is_studio()||!o.ink.is_empty()).then(|| o.clone()),
        id: leak(id),
        name: leak(name),
        category: MY_CATEGORY,
        bones,
        parts,
        eyes: turn(t.eyes),
        eye_shape: t.eye_shape,
        brows: t.brows,
        mouth: turn(t.mouth),
        jaw: t.jaw,
        default_rot: o.rot,
        default_size: o.size,
        default_face: o.face,
    })
}

/// Saves the object (pose and deformation included) as a new model of the library.
pub fn save_object(o: &Object3D) -> Result<(String, PathBuf), String> {
    let t = o.template().ok_or("modèle inconnu")?;
    let d = dir();
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let base = crate::model::safe_file_name(t.id.split('-').next().unwrap_or(t.id));
    let base_name = if o.ink.is_empty(){t.name.split(" (pose").next().unwrap_or(t.name)}else{"Croquis 3D"}.to_string();
    let mut n = 1;
    while d.join(format!("{base}-{n}.gltf")).exists() || obj3d::find(&format!("{base}-{n}")).is_some() {
        n += 1;
    }
    let id = format!("{base}-{n}");
    let name = format!("{base_name} (pose {n})");
    let baked = bake(o, &id, &name).ok_or("modèle inconnu")?;
    let text = serde_json::to_string_pretty(&to_gltf(&baked)).map_err(|e| e.to_string())?;
    let path = d.join(format!("{id}.gltf"));
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    reload();
    Ok((name, path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::obj3d::{builtin_templates, Camera};

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3 * (1.0 + a.abs().max(b.abs()))
    }

    #[test]
    fn every_model_survives_a_gltf_round_trip() {
        for t in builtin_templates() {
            let text = serde_json::to_string(&to_gltf(t)).unwrap();
            let doc: Value = serde_json::from_str(&text).unwrap();
            let r = from_gltf(&doc, "x").unwrap();
            // a file written under the app's former name reads the same
            for former in FORMER_NAMES {
                let old: Value = serde_json::from_str(&text.replace("\"croquade", &format!("\"{former}"))).unwrap();
                let o = from_gltf(&old, "x").unwrap();
                assert_eq!((o.id, o.bones.len(), o.parts.len(), o.jaw), (r.id, r.bones.len(), r.parts.len(), r.jaw));
            }
            assert_eq!(r.id, t.id);
            assert_eq!(r.name, t.name);
            assert_eq!(r.category, t.category);
            assert_eq!(r.bones.len(), t.bones.len(), "{}", t.id);
            assert_eq!(r.parts.len(), t.parts.len(), "{}", t.id);
            for (a, b) in r.bones.iter().zip(&t.bones) {
                assert_eq!(a.name, b.name);
                assert_eq!(a.parent, b.parent);
                assert!((0..3).all(|k| close(a.pivot[k], b.pivot[k])), "{} {}", t.id, a.name);
            }
            for (k, (a, b)) in r.parts.iter().zip(&t.parts).enumerate() {
                assert_eq!(a.bone, b.bone);
                assert!(a.prim == b.prim);
                // same volume: compare the full linear maps
                let ma = mm(&a.rot, &diag(a.radii));
                let mb = mm(&b.rot, &diag(b.radii));
                for i in 0..3 {
                    assert!(close(a.center[i], b.center[i]), "{} part {k}", t.id);
                    for j in 0..3 {
                        assert!((ma[i][j] - mb[i][j]).abs() < 2e-3, "{} part {k}: {ma:?} vs {mb:?}", t.id);
                    }
                }
            }
            assert_eq!(r.eyes.map(|d| d.part), t.eyes.map(|d| d.part));
            assert_eq!(r.mouth.map(|d| d.part), t.mouth.map(|d| d.part));
            assert_eq!(r.jaw, t.jaw);
            assert!(r.eye_shape == t.eye_shape);
            assert!(close(r.default_size, t.default_size));
        }
    }

    #[test]
    fn library_folder_is_filled_and_edits_are_kept() {
        let _shelf = SHELF.lock().unwrap_or_else(|e| e.into_inner());
        let home = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-home");
        let d = dir();
        assert!(d.starts_with(&home));
        let (n, errors) = init().unwrap();
        assert!(errors.is_empty(), "{errors:?}");
        assert!(n >= builtin_templates().len());
        // the person edits a model: it is kept on the next start, and read
        let cat = d.join("chat.gltf");
        let text = std::fs::read_to_string(&cat).unwrap().replace("\"nom\": \"Chat\"", "\"nom\": \"Mon chat\"");
        std::fs::write(&cat, &text).unwrap();
        init().unwrap();
        assert_eq!(std::fs::read_to_string(&cat).unwrap(), text);
        assert_eq!(obj3d::find("chat").unwrap().name, "Mon chat");
        // saving a posed object adds a model
        let mut o = Object3D::new(obj3d::find("chat").unwrap(), [480.0, 270.0], [0, 0, 0, 255]);
        o.set_joint(1, [0.3, 0.0, 0.0]);
        let (name, path) = save_object(&o).unwrap();
        assert!(path.exists());
        assert!(obj3d::templates().iter().any(|t| t.name == name && t.category == MY_CATEGORY));
        let _ = std::fs::remove_file(path);
        std::fs::write(&cat, std::fs::read_to_string(&cat).unwrap().replace("Mon chat", "Chat")).unwrap();
        obj3d::set_loaded(Vec::new());
    }

    #[test]
    fn plain_gltf_from_another_program_is_read() {
        // one cube mesh used twice, no Croquade data at all
        let doc = json!({
            "asset": {"version": "2.0"},
            "scenes": [{"nodes": [0]}],
            "nodes": [
                {"name": "Corps", "mesh": 0, "children": [1], "scale": [2.0, 1.0, 1.0]},
                {"name": "Bras", "translation": [1.0, 0.0, 0.0], "children": [2]},
                {"name": "Main", "mesh": 1, "translation": [0.5, 0.0, 0.0]}
            ],
            "meshes": [
                {"name": "Cube", "primitives": [{"attributes": {"POSITION": 0}}]},
                {"name": "Suzanne", "primitives": [{"attributes": {"POSITION": 1}}]}
            ],
            "accessors": [
                {"count": 8, "type": "VEC3", "componentType": 5126, "min": [-1, -1, -1], "max": [1, 1, 1]},
                {"count": 8, "type": "VEC3", "componentType": 5126, "min": [0, 0, 0], "max": [1, 2, 1]}
            ]
        });
        let t = from_gltf(&doc, "robot").unwrap();
        assert_eq!(t.id, "robot");
        assert_eq!(t.category, MY_CATEGORY);
        assert_eq!(t.bones.len(), 2);
        assert_eq!(t.parts.len(), 2);
        assert!(t.parts[0].prim == Prim::Box);
        assert!(t.parts[1].prim == Prim::Ell);
        assert!(close(t.parts[0].radii[0], 2.0));
        // the hand: under "Bras" (x = 2 in the scaled body), bounding box centre (0.5, 1, 0.5)
        assert!(close(t.parts[1].center[0], 2.0 * (1.0 + 0.5 + 0.5)), "{:?}", t.parts[1].center);
        assert_eq!(t.parts[1].bone, 1);
        let o = Object3D::new(&t, [480.0, 270.0], [0, 0, 0, 255]);
        let _ = o;
    }

    #[test]
    fn baked_pose_keeps_the_look() {
        let t = obj3d::find("chat").unwrap();
        let cam = Camera::default();
        let mut o = Object3D::new(t, [480.0, 270.0], [0, 0, 0, 255]);
        o.set_joint(t.bone_index("Tête").unwrap(), [0.5, 0.2, 0.0]);
        o.stretch = [1.3, 1.0, 1.0];
        let baked = bake(&o, "chat-test", "Chat (pose test)").unwrap();
        // drawing the baked model at rest gives the same volumes as the posed object
        let a = o.pose(&cam).unwrap();
        let mut o2 = o.clone();
        o2.stretch = [1.0; 3];
        o2.joints = vec![[0.0; 3]; baked.bones.len()];
        let b: Vec<_> = {
            let g = o2.global(&cam);
            baked
                .parts
                .iter()
                .map(|p| g.then(&Aff { m: mm(&p.rot, &diag(p.radii)), t: p.center }).t)
                .collect()
        };
        for (wa, cb) in a.iter().zip(&b) {
            for k in 0..3 {
                assert!((wa.c[k] - cb[k]).abs() < 0.5, "{:?} vs {:?}", wa.c, cb);
            }
        }
    }
}

pub const MODELS:&str="Mes modèles 3D";

fn reference_document(o:&Object3D,id:&str,name:&str)->Result<Value,String>{
    let mut model=o.clone();
    model.joints.fill([0.;3]);
    model.pos=[480.,270.];
    model.depth=0.;
    model.rot=[0.;3];
    model.color=[39,44,55,255];
    model.width=2.5;
    model.brush=0;
    if model.link.is_none(){crate::mouth::say(&mut model,0);}else{model.say=0;}
    model.model_name=name.into();
    let (vertices,indices)=crate::ink::reference_mesh(&model);
    if indices.is_empty(){return Err("Fermez le contour avant d’enregistrer le modèle.".into())}
    let mut buf=Vec::new();
    let mut min=[f32::MAX;3];
    let mut max=[f32::MIN;3];
    for p in &vertices{
        for j in 0..3{
            min[j]=min[j].min(p[j]);max[j]=max[j].max(p[j]);
            buf.extend(p[j].to_le_bytes());
        }
    }
    let off=buf.len();
    for index in &indices{buf.extend(index.to_le_bytes());}
    Ok(json!({
        "asset":{"version":"2.0","generator":"Croquade"},
        "scene":0,"scenes":[{"name":name,"nodes":[0],"extras":{"croquade":{
            "format":1,"id":id,"nom":name,"categorie":MODELS,"taille":model.size,"personnage":model
        }}}],
        "nodes":[{"name":name,"children":[1]},{"name":"Surface","mesh":0}],
        "meshes":[{"name":name,"primitives":[{"attributes":{"POSITION":0},"indices":1}]}],
        "accessors":[{"bufferView":0,"componentType":5126,"count":vertices.len(),"type":"VEC3","min":min,"max":max},
                     {"bufferView":1,"componentType":5125,"count":indices.len(),"type":"SCALAR"}],
        "bufferViews":[{"buffer":0,"byteLength":off,"target":34962},
                       {"buffer":0,"byteOffset":off,"byteLength":buf.len()-off,"target":34963}],
        "buffers":[{"byteLength":buf.len(),"uri":format!("data:application/octet-stream;base64,{}",b64(&buf))}]
    }))
}

pub fn reference_id(name:&str)->String{format!("modele-{}",crate::model::safe_file_name(name.trim()))}
/// A model was already saved under this name.
pub fn reference_exists(name:&str)->bool{
    !name.trim().is_empty()&&dir().join(format!("{}.gltf",reference_id(name))).exists()
}
/// A name close to this one that no saved model bears.
pub fn free_name(name:&str)->String{
    if !reference_exists(name){return name.into()}
    (2..).map(|k|format!("{name} {k}")).find(|n|!reference_exists(n)).unwrap()
}
/// The person's own models: everything but the samples that come with the app.
pub fn own()->Vec<&'static Template>{
    obj3d::templates().into_iter().filter(|t|!obj3d::builtin_templates().iter().any(|b|b.id==t.id)).collect()
}
/// Writes a model file. The version it replaces is kept beside it (.ancien).
fn write_reference(folder:&Path,o:&Object3D,name:&str)->Result<bool,String>{
    let id=reference_id(name);
    let text=reference_document(o,&id,name)?.to_string();
    let path=folder.join(format!("{id}.gltf"));
    let fresh=folder.join(format!("{id}.nouveau"));
    std::fs::create_dir_all(folder).map_err(|e|e.to_string())?;
    std::fs::write(&fresh,text).map_err(|e|e.to_string())?;
    let replaced=path.exists();
    if replaced{std::fs::copy(&path,folder.join(format!("{id}.ancien"))).map_err(|e|e.to_string())?;}
    std::fs::rename(&fresh,&path).map_err(|e|e.to_string())?;
    Ok(replaced)
}
/// Saves a model of the workshop with its colours, or updates the one of that name.
pub fn save_reference(o:&Object3D,name:&str)->Result<String,String>{
    let name=name.trim();
    if name.is_empty(){return Err("Donnez un nom au modèle.".into())}
    let replaced=write_reference(&dir(),o,name)?;
    reload();
    if obj3d::find(&reference_id(name)).is_none(){return Err("Impossible de relire le modèle.".into())}
    Ok(if replaced{format!("« {name} » mis à jour, couleurs comprises.")}else{format!("« {name} » ajouté à vos objets, couleurs comprises.")})
}

/// Repainting a saved model and saving it again under its name keeps the new colours.
#[test]
fn saved_model_is_updated_with_its_colours(){
    let folder=std::env::temp_dir().join(format!("croquade-essai-{}",std::process::id()));
    let mut o=crate::sketch::fit(&crate::sketch::owl()[0]).unwrap();
    assert_eq!(write_reference(&folder,&o,"Ma chouette"),Ok(false));
    let file=folder.join(format!("{}.gltf",reference_id("Ma chouette")));
    let read=||Object3D::new(&read_file(&file).unwrap(),[480.,270.],[40,43,56,255]);
    assert!(read().paint.is_empty());
    let view=crate::paint::view(&o,&obj3d::Camera::default()).unwrap();
    let hit=view.hit([480.,300.]).unwrap();
    let piece=view.mesh.piece(hit.part);
    o.paint.fill(piece,None,Some([200,30,40,255]),None);
    o.paint.strokes.push(crate::paint::PaintStroke{brush:3,color:[60,110,200,255],size:0.4,free:false,from:0.,total:0.,
        pts:vec![crate::paint::Dab::new(hit.p,piece),crate::paint::Dab::new(obj3d::add(hit.p,[0.2,0.,0.]),piece)]});
    assert_eq!(write_reference(&folder,&o,"Ma chouette"),Ok(true));
    let copy=read();
    assert!(copy.paint==o.paint&&copy.ink==o.ink);
    assert!(!crate::paint::render(&copy,&obj3d::Camera::default()).is_empty());
    assert!(folder.join(format!("{}.ancien",reference_id("Ma chouette"))).exists());
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn named_mesh_is_independent_of_brush_and_pose(){
    let [face,profile]=crate::sketch::owl();
    let mut o=crate::sketch::fit(&face).unwrap();
    o.profile=profile;
    o.rot=[0.6,0.2,0.];
    o.brush=2;
    o.set_joint(4,[0.2,0.,0.4]);
    let doc=reference_document(&o,"modele-test","Hulotte").unwrap();
    assert!(doc["accessors"][1]["count"].as_u64().unwrap()>300);
    let parsed:Value=serde_json::from_str(&doc.to_string()).unwrap();
    let t=from_gltf(&parsed,"fallback").unwrap();
    assert_eq!(t.name,"Hulotte");
    assert_eq!(t.category,MODELS);
    let mut copy=Object3D::new(&t,[480.,270.],[29,36,47,255]);
    assert_eq!(copy.ink,o.ink);
    assert_eq!(copy.profile,o.profile);
    assert_eq!(copy.brush,0);
    assert_eq!(copy.rot,[0.;3]);
    assert_eq!(copy.joint(4),[0.;3]);
    let cam=obj3d::Camera::default();
    let mut sheet=image::RgbaImage::new(1200,460);
    let mut previous=Vec::new();
    for i in 0..3{
        copy.brush=i;
        copy.size=50.;
        copy.width=3.5;
        let d=crate::model::Drawing{strokes:vec![],objects:vec![copy.clone()]};
        let lines=d.visible_strokes(&cam);
        assert!(lines!=previous);
        previous=lines;
        let tile=crate::export::render_image(&d,&cam,960);
        image::imageops::overlay(&mut sheet,&image::imageops::crop_imm(&tile,280,40,400,460).to_image(),i as i64*400,0);
    }
    std::fs::create_dir_all("shots").unwrap();
    sheet.save("shots/brushes.png").unwrap();
}

/// A library model retouched in the workshop is saved with its drawings and skeleton.
#[test]
fn transferred_model_is_saved_and_read_back(){
    let t=obj3d::find("trex").unwrap();
    let mut o=Object3D::new(t,[480.,270.],[40,43,56,255]);
    let (views,link)=crate::transfer::draw(&o).unwrap();
    o.ink=views[0].iter().map(|l|l.iter().map(|p|link.model(0,*p)).collect()).collect();
    for p in &mut o.ink[0]{p[1]*=1.2;}
    o.profile=views[1].clone();
    o.link=Some(link);
    let doc=reference_document(&o,"modele-essai","Rex dodu").unwrap();
    assert!(doc["accessors"][1]["count"].as_u64().unwrap()>3000);
    let parsed:Value=serde_json::from_str(&doc.to_string()).unwrap();
    let copy=Object3D::new(&from_gltf(&parsed,"x").unwrap(),o.pos,o.color);
    assert_eq!(copy.template,"trex");
    assert_eq!(copy.link.as_ref().unwrap().pieces.len(),o.link.as_ref().unwrap().pieces.len());
    let cam=obj3d::Camera::default();
    assert_eq!(copy.joint_handles(&cam).len(),t.bones.len()-1);
    assert!(!crate::ink::render(&copy,&cam).is_empty());
}

/// A model is saved with its mouth, shut.
#[test]
fn saved_model_keeps_its_mouth(){
    let mut o=crate::sketch::fit(&crate::sketch::owl()[0]).unwrap();
    o.mouth=Some(crate::mouth::Mouth::new(false).to_model([150.,160.,30.]));
    crate::mouth::say(&mut o,3);
    let doc=reference_document(&o,"modele-bouche","Bavarde").unwrap();
    let t=from_gltf(&serde_json::from_str(&doc.to_string()).unwrap(),"fallback").unwrap();
    let copy=Object3D::new(Box::leak(Box::new(t)),[480.,270.],[40,43,56,255]);
    assert!(copy.mouth==o.mouth&&copy.say==0&&copy.face.mouth_open==0.);
}
