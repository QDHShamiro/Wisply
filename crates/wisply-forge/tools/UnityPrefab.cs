// Wisply Forge -> Unity prefab. Put this file in Assets/Editor and run
//   Unity -batchmode -quit -projectPath P -executeMethod WisplyForge.UnityPrefab.Build
//         -forgeModel Assets/Forge/x/x.fbx [-forgeShot C:/out/x_unity.png]
// (tools/unity_prefab.sh does all of that). It imports the model (Humanoid if rigged, looping
// Idle/Walk/Run), adds an Animator controller (Speed: Idle < 0.1 < Walk < 2.5 < Run), a LODGroup
// over the *_LODn meshes and a collider (UCX_ meshes, else a capsule for people, else a box),
// saves Assets/Forge/x/x.prefab and prints one line: WISPLY_PREFAB {json}. Exit code 0 = all good.
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using UnityEditor;
using UnityEditor.Animations;
using UnityEngine;

namespace WisplyForge
{
    public static class UnityPrefab
    {
        static string Arg(string name)
        {
            var a = System.Environment.GetCommandLineArgs();
            int i = System.Array.IndexOf(a, name);
            return i >= 0 && i + 1 < a.Length ? a[i + 1] : null;
        }

        public static void Build()
        {
            var problems = new List<string>();
            var report = new List<string>();
            string path = Arg("-forgeModel");
            if (path == null || !File.Exists(path))
            {
                Debug.LogError("WISPLY_PREFAB {\"ok\":false,\"error\":\"-forgeModel not found: " + path + "\"}");
                EditorApplication.Exit(2);
                return;
            }
            AssetDatabase.ImportAsset(path, ImportAssetOptions.ForceSynchronousImport);
            var mi = (ModelImporter)AssetImporter.GetAtPath(path);
            bool rigged = AssetDatabase.LoadAllAssetsAtPath(path).OfType<GameObject>()
                .Any(g => g.GetComponentsInChildren<SkinnedMeshRenderer>(true).Length > 0);
            if (rigged)
            {
                mi.animationType = ModelImporterAnimationType.Human;
                mi.avatarSetup = ModelImporterAvatarSetup.CreateFromThisModel;
                mi.importAnimation = true;
                mi.SaveAndReimport();
                var clips = mi.defaultClipAnimations;
                foreach (var c in clips)
                {
                    c.loopTime = true;
                    c.lockRootRotation = true;
                    c.lockRootHeightY = true;
                    c.lockRootPositionXZ = true;
                    c.keepOriginalOrientation = true;
                    c.keepOriginalPositionY = true;
                    c.keepOriginalPositionXZ = true;
                }
                mi.clipAnimations = clips;
                mi.SaveAndReimport();
            }
            var assets = AssetDatabase.LoadAllAssetsAtPath(path);
            var avatar = assets.OfType<Avatar>().FirstOrDefault();
            var anims = assets.OfType<AnimationClip>().Where(c => !c.name.StartsWith("__preview__")).ToList();
            report.Add("\"takes\":[" + string.Join(",", mi.importedTakeInfos.Select(t => "\"" + t.name + "\"")) + "]");
            report.Add("\"clips\":[" + string.Join(",", anims.Select(c => "\"" + c.name + "\"")) + "]");
            if (rigged)
            {
                bool human = avatar != null && avatar.isValid && avatar.isHuman;
                report.Add("\"humanoid\":" + (human ? "true" : "false"));
                if (!human) problems.Add("avatar is not a valid Humanoid");
                foreach (var need in new[] { "Idle", "Walk" })
                    if (!anims.Any(c => c.name == need)) problems.Add("clip " + need + " missing");
            }

            var model = AssetDatabase.LoadAssetAtPath<GameObject>(path);
            var go = (GameObject)PrefabUtility.InstantiatePrefab(model);
            string dir = Path.GetDirectoryName(path).Replace('\\', '/');
            string name = Path.GetFileNameWithoutExtension(path);

            // animator controller
            var animator = go.GetComponent<Animator>();
            if (rigged && anims.Count > 0)
            {
                if (animator == null) animator = go.AddComponent<Animator>();
                var ctrl = AnimatorController.CreateAnimatorControllerAtPath(dir + "/" + name + ".controller");
                ctrl.AddParameter("Speed", AnimatorControllerParameterType.Float);
                var sm = ctrl.layers[0].stateMachine;
                var states = new Dictionary<string, AnimatorState>();
                foreach (var n in new[] { "Idle", "Walk", "Run" })
                {
                    var clip = anims.FirstOrDefault(c => c.name == n);
                    if (clip == null) continue;
                    var st = sm.AddState(n);
                    st.motion = clip;
                    states[n] = st;
                }
                if (states.ContainsKey("Idle")) sm.defaultState = states["Idle"];
                void Link(string a, string b, AnimatorConditionMode m, float v)
                {
                    if (!states.ContainsKey(a) || !states.ContainsKey(b)) return;
                    var t = states[a].AddTransition(states[b]);
                    t.hasExitTime = false;
                    t.duration = 0.2f;
                    t.AddCondition(m, v, "Speed");
                }
                Link("Idle", "Walk", AnimatorConditionMode.Greater, 0.1f);
                Link("Walk", "Idle", AnimatorConditionMode.Less, 0.1f);
                Link("Walk", "Run", AnimatorConditionMode.Greater, 2.5f);
                Link("Run", "Walk", AnimatorConditionMode.Less, 2.5f);
                animator.runtimeAnimatorController = ctrl;
                if (avatar != null) animator.avatar = avatar;
                animator.applyRootMotion = false;
            }

            // LODGroup over name_LOD0, name_LOD1 ...
            var rx = new Regex(@"_LOD(\d+)$");
            var lodGroup = go.GetComponent<LODGroup>();
            var byLevel = new SortedDictionary<int, List<Renderer>>();
            foreach (var r in go.GetComponentsInChildren<Renderer>(true))
            {
                var m = rx.Match(r.name);
                if (!m.Success) continue;
                int k = int.Parse(m.Groups[1].Value);
                if (!byLevel.ContainsKey(k)) byLevel[k] = new List<Renderer>();
                byLevel[k].Add(r);
            }
            if (lodGroup == null && byLevel.Count > 1)
            {
                lodGroup = go.AddComponent<LODGroup>();
                var cut = new[] { 0.5f, 0.2f, 0.06f, 0.02f, 0.01f, 0.005f };
                var lods = byLevel.Values.Select((rs, i) => new LOD(cut[Mathf.Min(i, cut.Length - 1)], rs.ToArray())).ToArray();
                lodGroup.SetLODs(lods);
                lodGroup.RecalculateBounds();
            }
            report.Add("\"lods\":" + (lodGroup != null ? lodGroup.lodCount : 0));

            // collider: UCX_ meshes (convex), else a capsule for a person, else a box
            var ucx = go.GetComponentsInChildren<MeshFilter>(true).Where(f => f.name.StartsWith("UCX_")).ToList();
            var b = new Bounds(go.transform.position, Vector3.zero);
            bool first = true;
            foreach (var r in go.GetComponentsInChildren<Renderer>(true))
            {
                if (r.name.StartsWith("UCX_")) continue;
                if (first) { b = r.bounds; first = false; } else b.Encapsulate(r.bounds);
            }
            string colKind;
            if (ucx.Count > 0)
            {
                foreach (var f in ucx)
                {
                    var mc = f.gameObject.AddComponent<MeshCollider>();
                    mc.sharedMesh = f.sharedMesh;
                    mc.convex = true;
                    var mr = f.GetComponent<MeshRenderer>();
                    if (mr != null) Object.DestroyImmediate(mr);
                }
                colKind = "mesh";
            }
            else if (rigged)
            {
                var cap = go.AddComponent<CapsuleCollider>();
                cap.center = go.transform.InverseTransformPoint(b.center);
                cap.height = b.size.y;
                cap.radius = Mathf.Min(b.size.y * 0.5f, Mathf.Max(b.size.x, b.size.z) * 0.35f);
                cap.direction = 1;
                colKind = "capsule";
            }
            else
            {
                var box = go.AddComponent<BoxCollider>();
                box.center = go.transform.InverseTransformPoint(b.center);
                box.size = b.size;
                colKind = "box";
            }
            report.Add("\"collider\":\"" + colKind + "\"");
            report.Add("\"size\":[" + F(b.size.x) + "," + F(b.size.y) + "," + F(b.size.z) + "]");

            // proof that the clips move the body: the left foot and hand between two times
            string shot = Arg("-forgeShot");
            var frames = new List<Texture2D>();
            if (rigged && animator != null && avatar != null && avatar.isHuman)
            {
                var moves = new List<string>();
                foreach (var clip in anims)
                {
                    var foot = animator.GetBoneTransform(HumanBodyBones.LeftFoot);
                    var hand = animator.GetBoneTransform(HumanBodyBones.LeftHand);
                    var upper = animator.GetBoneTransform(HumanBodyBones.LeftUpperArm);
                    var elbow = animator.GetBoneTransform(HumanBodyBones.LeftLowerArm);
                    Vector3 f0 = Vector3.zero, h0 = Vector3.zero;
                    float footMax = 0f, handMax = 0f, armOut = 0f;
                    for (int i = 0; i <= 8; i++)
                    {
                        clip.SampleAnimation(animator.gameObject, clip.length * i / 8f);
                        if (i == 0) { f0 = foot.position; h0 = hand.position; }
                        footMax = Mathf.Max(footMax, (foot.position - f0).magnitude);
                        handMax = Mathf.Max(handMax, (hand.position - h0).magnitude);
                        // how far the upper arm stands out sideways from hanging straight down
                        var arm = elbow.position - upper.position;
                        float side = Mathf.Abs(Vector3.Dot(arm, animator.transform.right));
                        armOut = Mathf.Max(armOut, Mathf.Atan2(side, -Vector3.Dot(arm, Vector3.up)) * Mathf.Rad2Deg);
                        if (clip.name == "Walk" && shot != null && i % 2 == 0 && i < 8)
                            frames.Add(Render(go, b));
                    }
                    moves.Add("\"" + clip.name + "\":{\"foot_cm\":" + F(footMax * 100) + ",\"hand_cm\":" + F(handMax * 100) + ",\"arm_out_deg\":" + F(armOut) + "}");
                    if (armOut > 25f) problems.Add(clip.name + ": the arm stands out " + F(armOut) + " deg from the body");
                    if (clip.name == "Walk" && footMax < 0.15f) problems.Add("Walk moves the foot only " + F(footMax * 100) + " cm");
                    if (clip.name == "Idle" && footMax > 0.05f) problems.Add("Idle moves the foot " + F(footMax * 100) + " cm");
                }
                report.Add("\"moves\":{" + string.Join(",", moves) + "}");
            }
            else if (shot != null)
            {
                frames.Add(Render(go, b));
            }
            if (shot != null && frames.Count > 0)
            {
                int s = frames[0].width;
                var strip = new Texture2D(s * frames.Count, s, TextureFormat.RGB24, false);
                for (int i = 0; i < frames.Count; i++) strip.SetPixels(i * s, 0, s, s, frames[i].GetPixels());
                strip.Apply();
                File.WriteAllBytes(shot, strip.EncodeToPNG());
                report.Add("\"shot\":\"" + shot.Replace('\\', '/') + "\"");
            }

            string prefabPath = dir + "/" + name + ".prefab";
            PrefabUtility.SaveAsPrefabAsset(go, prefabPath);
            Object.DestroyImmediate(go);
            AssetDatabase.SaveAssets();
            // reload the saved prefab and check what a game would get
            var saved = AssetDatabase.LoadAssetAtPath<GameObject>(prefabPath);
            if (saved == null) problems.Add("prefab not saved");
            else
            {
                if (byLevel.Count > 1 && (saved.GetComponent<LODGroup>() == null || saved.GetComponent<LODGroup>().lodCount < 2))
                    problems.Add("LODGroup missing in the prefab");
                if (saved.GetComponentsInChildren<Collider>(true).Length == 0) problems.Add("collider missing in the prefab");
                if (rigged && (saved.GetComponent<Animator>() == null || saved.GetComponent<Animator>().runtimeAnimatorController == null))
                    problems.Add("animator controller missing in the prefab");
            }
            report.Add("\"prefab\":\"" + prefabPath + "\"");
            report.Add("\"problems\":[" + string.Join(",", problems.Select(p => "\"" + p + "\"")) + "]");
            bool ok = problems.Count == 0;
            Debug.Log("WISPLY_PREFAB {\"ok\":" + (ok ? "true" : "false") + "," + string.Join(",", report) + "}");
            EditorApplication.Exit(ok ? 0 : 1);
        }

        static string F(float v) => v.ToString("0.###", System.Globalization.CultureInfo.InvariantCulture);

        static Texture2D Render(GameObject go, Bounds b)
        {
            const int S = 512;
            var camGo = new GameObject("forge_cam");
            var cam = camGo.AddComponent<Camera>();
            cam.clearFlags = CameraClearFlags.SolidColor;
            cam.backgroundColor = new Color(0.82f, 0.84f, 0.88f);
            cam.fieldOfView = 30f;
            float dist = b.size.magnitude / (2f * Mathf.Tan(15f * Mathf.Deg2Rad)) * 1.05f;
            var look = b.center;
            cam.transform.position = look + new Vector3(1f, 0.25f, 0.8f).normalized * dist;
            cam.transform.LookAt(look);
            cam.nearClipPlane = 0.05f;
            cam.farClipPlane = dist * 4f;
            var lightGo = new GameObject("forge_sun");
            var light = lightGo.AddComponent<Light>();
            light.type = LightType.Directional;
            light.intensity = 1.2f;
            lightGo.transform.rotation = Quaternion.Euler(40f, -30f, 0f);
            // edit mode does not skin before cam.Render: draw baked copies of LOD0 instead
            var temps = new List<GameObject>();
            var off = new List<Renderer>();
            foreach (var r in go.GetComponentsInChildren<Renderer>())
            {
                if (!r.enabled) continue;
                if (Regex.IsMatch(r.name, "_LOD[1-9][0-9]*$")) { r.enabled = false; off.Add(r); continue; }
                if (!(r is SkinnedMeshRenderer smr)) continue;
                var baked = new Mesh();
                smr.BakeMesh(baked, true);
                var t = new GameObject("forge_baked");
                t.transform.SetPositionAndRotation(smr.transform.position, smr.transform.rotation);
                t.AddComponent<MeshFilter>().sharedMesh = baked;
                t.AddComponent<MeshRenderer>().sharedMaterials = smr.sharedMaterials;
                temps.Add(t);
                smr.enabled = false;
                off.Add(smr);
            }
            var rt = new RenderTexture(S, S, 24);
            cam.targetTexture = rt;
            cam.Render();
            foreach (var r in off) r.enabled = true;
            foreach (var t in temps) Object.DestroyImmediate(t);
            RenderTexture.active = rt;
            var tex = new Texture2D(S, S, TextureFormat.RGB24, false);
            tex.ReadPixels(new Rect(0, 0, S, S), 0, 0);
            tex.Apply();
            RenderTexture.active = null;
            cam.targetTexture = null;
            Object.DestroyImmediate(rt);
            Object.DestroyImmediate(camGo);
            Object.DestroyImmediate(lightGo);
            return tex;
        }
    }
}
