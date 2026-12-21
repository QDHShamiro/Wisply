using UnityEditor;
using UnityEngine;
// Imports every FBX in Assets/H as Humanoid and prints whether Unity built a valid human avatar.
public static class UnityHumanProbe {
    public static void Run() {
        AssetDatabase.Refresh();
        foreach (var g in AssetDatabase.FindAssets("t:Model", new[] { "Assets/H" })) {
            var path = AssetDatabase.GUIDToAssetPath(g);
            var imp = (ModelImporter)AssetImporter.GetAtPath(path);
            imp.animationType = ModelImporterAnimationType.Human;
            imp.avatarSetup = ModelImporterAvatarSetup.CreateFromThisModel;
            imp.SaveAndReimport();
            Avatar av = null;
            foreach (var o in AssetDatabase.LoadAllAssetsAtPath(path)) if (o is Avatar a) av = a;
            var go = AssetDatabase.LoadAssetAtPath<GameObject>(path);
            var inst = Object.Instantiate(go);
            var b = new Bounds(); bool first = true; int tris = 0, bones = 0, uv2 = 0;
            foreach (var r in inst.GetComponentsInChildren<SkinnedMeshRenderer>()) {
                r.updateWhenOffscreen = true;
                if (first) { b = r.bounds; first = false; } else b.Encapsulate(r.bounds);
                tris += r.sharedMesh.triangles.Length / 3; bones = Mathf.Max(bones, r.bones.Length);
                var u2 = new System.Collections.Generic.List<Vector2>(); r.sharedMesh.GetUVs(1, u2); uv2 += u2.Count;
            }
            string mapped = "";
            if (av != null && av.isHuman) {
                var anim = inst.GetComponent<Animator>() ?? inst.AddComponent<Animator>();
                anim.avatar = av;
                foreach (var hb in new[] { HumanBodyBones.Hips, HumanBodyBones.Head, HumanBodyBones.LeftHand, HumanBodyBones.RightFoot })
                    mapped += hb + "=" + (anim.GetBoneTransform(hb) ? anim.GetBoneTransform(hb).name : "none") + " ";
            }
            Debug.Log($"HPROBE {path} valid={(av != null && av.isValid)} human={(av != null && av.isHuman)} height={b.size.y:F3} tris={tris} bones={bones} uv2={uv2} {mapped}");
        }
    }
}
