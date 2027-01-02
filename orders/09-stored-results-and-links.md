# stored-results-and-links

Base: origin/fuzz-the-programs, because it changes the same functions of src/pipeline/cache.rs and src/hooks/run.rs. Seven faults found by reading; the first is already repaired in 0.1.11 (branch release-0.1.11-trial, function link_on_the_way): take that repair over and keep its two tests. All of them need a test that fails without the repair, seen red once.

1. A stored result is written through a symbolic link over a source file. Rule: when a link is in the way of anything that is put back, nothing is put back, the task runs and one line says why. rasp removes no link that a user made. Prove it on Windows as well, with a junction (mklink /J) and with a symbolic link: the repair of 0.1.11 is only tested on Linux and macOS.
2. The outputs of two tasks overlap (types writes dist/types/**, build writes dist/**, no deps between them): the stored result of build puts the old files of types back. Decided: a task is not stored when one of its output files also matches the outputs of another task that it neither depends on nor is needed by, directly or through others. Look at all tasks of the configuration, not only those of this run. One line names both tasks and the way out (`deps`).
3. The outputs folder itself is a link (dist leads to another disk, outputs = ["dist/**"]): nothing below it is stored, and the next run is "cached" with an empty folder. Decided: such a task is not stored and says why (link_to_the_outputs in the same branch of 0.1.11 does this for patterns with a star; look at plain names such as `dist` too). Links inside an outputs folder stay as they are.
4. An output whose name holds a backslash or is not UTF-8 comes back under another name: not stored, with the reason.
5. The processor is missing in the key on macOS: Intel and Apple silicon Macs that share a cache swap programs.
6. A parallel hook waits as long as a background program holds its output: [hooks.post-checkout] parallel = true, commands = [{ run = "sleep 600 &" }], then git checkout waits ten minutes. src/hooks/run.rs, holds_its_output and finish_job. Use what `rasp run` has for it (child::Heard): it stops waiting after 2 seconds.

7. outputs = ["src/**"] for a task that writes one file into src: files that match outputs do not count for the key, even when inputs names them, so an edited src/hand.js is put back to its old text. A small repair for 0.1.11 is on branch release-0.1.11-trial-edits (files_that_git_sees): take it over with its tests. For 0.2.0 add two things. First a warning, in rasp run and rasp plan, when outputs covers files that inputs names as well, with the way out. Second the exact rule, if it is small: a file on disk that differs from what rasp itself last wrote or saw as the result of this task was changed by somebody else; then nothing is put back, the task runs and the file is named. Generated files that are checked in must not make a task run again after each switch of branches. New files below outputs are never deleted.
   An independent reader found these gaps in the small repair; it is not in 0.1.11 because of them, so build it properly here:
   - Two tasks that write the same checked-in file (gen writes src/gen/**, fmt formats it in place, deps = ["gen"]) must not run again every time. What another task of the same configuration wrote is not an edit by a person.
   - A file renamed only in case (src/hand to src/Hand on macOS or Windows) or in another Unicode form is still overwritten, because the names are compared as text. Overwrite only what is known to be ignored or known to be written by rasp.
   - The links of a result: when a person has put a real file of their own in the place of a stored link, rasp deletes it and makes the link again. Nothing of a person is deleted.
   - chmod +x on a file with the same content is undone by the next cached run.
   - A cwd inside an ignored folder, and a .gitignore that matches only without regard to case, give a wrong message. The message names the way out.
   - rasp plan says "cached" for a task that will run because of this or because of a link. site/src/pages/docs/pipelines.astro says "rewriting only files that differ": bring it up to date.

None of this may make usual runs slower: rasp run with everything cached, 200 packages and 20,000 output files, before and after.
Push wip-stored-results-and-links often, WORK-REPORT.md with READY at the end. Finish by 20:00 UTC.

A suggested patch for 1, 3, 4 and 5 from the reader, never compiled. Where it removes links, the rule in point 1 counts, not the patch:

```diff
diff -u -r a/src/pipeline/cache.rs b/src/pipeline/cache.rs
--- a/src/pipeline/cache.rs	2027-01-02 19:57:05
+++ b/src/pipeline/cache.rs	2027-01-02 19:57:05
@@ -927,6 +927,34 @@
     folder.join(format!("{relative}~"))
 }
 
+fn link_above<'a>(top: &Path, names: impl Iterator<Item = &'a Path>) -> Option<PathBuf> {
+    let folders: BTreeSet<&Path> = names.flat_map(|name| name.ancestors().skip(1)).collect();
+    folders
+        .into_iter()
+        .filter(|folder| !folder.as_os_str().is_empty())
+        .map(|folder| top.join(folder))
+        .find(|folder| folder.is_symlink())
+}
+
+fn refuse_outputs_behind_links(top: &Path, outputs: &[String]) -> Result<()> {
+    for output in outputs.iter().filter(|output| !output.starts_with('!')) {
+        let pattern = plain(output);
+        let start = fixed_start(&pattern);
+        let name = if start == pattern {
+            PathBuf::from(start)
+        } else {
+            Path::new(start).join("*")
+        };
+        if let Some(link) = link_above(top, std::iter::once(name.as_path())) {
+            anyhow::bail!(
+                "the output `{output}` lies behind the link {} and could not be brought back; set `cwd` to the folder that it leads to",
+                link.display()
+            );
+        }
+    }
+    Ok(())
+}
+
 impl Cache {
     pub(crate) fn new(root: &Path) -> Self {
         let dir = crate::cache::configured_dir(root).unwrap_or_else(|| root.join(DIR));
@@ -1019,15 +1047,22 @@
             return Ok(None);
         }
         let produced = Patterns::new(&node.spec.outputs)?;
+        let top = dunce::canonicalize(&node.dir)?;
+        refuse_outputs_behind_links(&top, &node.spec.outputs)?;
         let all = self.outputs_dir(&record.key);
         std::fs::create_dir_all(&all)?;
         let target = crate::cache::readable_by_all(0o777).tempdir_in(&all)?;
         let cache = dunce::canonicalize(&self.dir)?;
-        for entry in walk(&dunce::canonicalize(&node.dir)?, Wanted::Outputs)?.entries {
+        for entry in walk(&top, Wanted::Outputs)?.entries {
             let (relative, path) = (entry.name, entry.path);
             if !produced.matches(&relative) || path.starts_with(&cache) {
                 continue;
             }
+            anyhow::ensure!(
+                top.join(&relative) == path,
+                "the output {} could not be brought back, because its name holds a backslash or is not UTF-8",
+                path.display()
+            );
             if entry.kind == Kind::Folder {
                 let below = rasp_write::list(&path)
                     .with_context(|| format!("cannot read output {}", path.display()))?;
@@ -1093,6 +1128,14 @@
     pub(crate) fn restore(&self, node: &Node, record: &Record) -> Result<usize> {
         let source = self.outputs_dir(&record.key);
         let source = source.join(record.folder.as_deref().unwrap_or_default());
+        let names = record.outputs.iter().chain(record.links.keys());
+        let names = names.chain(&record.empty_folders).map(Path::new);
+        if let Some(link) = link_above(&node.dir, names) {
+            anyhow::bail!(
+                "the task runs again, because {} is a link now and its cached outputs would be written behind it",
+                link.display()
+            );
+        }
         let mut restored = 0;
         for (relative, digest) in record.outputs.iter().zip(&record.digests) {
             let cached = kept_as(&source, relative);
@@ -1109,6 +1152,9 @@
                 cached.display()
             );
             let permissions = std::fs::metadata(&cached)?.permissions();
+            if destination.is_symlink() {
+                std::fs::remove_file(&destination)?;
+            }
             if rasp_write::read(&destination).ok().as_deref() != Some(bytes.as_slice()) {
                 if let Some(parent) = destination.parent() {
                     std::fs::create_dir_all(parent)?;
diff -u -r a/src/pipeline/machine.rs b/src/pipeline/machine.rs
--- a/src/pipeline/machine.rs	2027-01-02 19:57:05
+++ b/src/pipeline/machine.rs	2027-01-02 19:57:05
@@ -491,7 +491,7 @@
         add_scripts_of_packages(&mut programs, node, &loaded.root);
         tools = programs::tools(&loaded.around, programs);
     }
-    let mut all = Vec::new();
+    let mut all = std::env::consts::ARCH.as_bytes().to_vec();
     add_variables(&mut all, node, &named, tools.contains_key("java"));
     for tool in tools.values() {
         all.extend(&tool.seen);
diff -u -r a/tests/pipeline_outputs.rs b/tests/pipeline_outputs.rs
--- a/tests/pipeline_outputs.rs	2027-01-02 19:57:05
+++ b/tests/pipeline_outputs.rs	2027-01-02 19:57:05
@@ -87,3 +87,49 @@
         assert!(dir.path().join("dist/deep/a").is_file(), "{outputs}");
     }
 }
+
+#[test]
+fn a_cached_output_is_not_written_through_a_link() {
+    let script = "mkdir -p dist/lib && cp a dist/app && cp a dist/lib/app";
+    for (linked, target, source) in [
+        ("dist/app", "../src/app", "src/app"),
+        ("dist/lib", "../src", "src/app"),
+    ] {
+        let dir = project(script, "dist/**");
+        let at = |name: &str| dir.path().join(name);
+        std::fs::create_dir_all(at("src")).unwrap();
+        std::fs::write(at(source), "source").unwrap();
+        let first = run(dir.path(), &["run", "make"]);
+        assert!(!first.contains("make cached"), "{first}");
+        if at(linked).is_dir() {
+            std::fs::remove_dir_all(at(linked)).unwrap();
+        } else {
+            std::fs::remove_file(at(linked)).unwrap();
+        }
+        std::os::unix::fs::symlink(target, at(linked)).unwrap();
+        let again = run(dir.path(), &["run", "make"]);
+        if linked == "dist/app" {
+            assert!(again.contains("make cached"), "{again}");
+            assert_eq!(std::fs::read_to_string(at(source)).unwrap(), "source");
+            assert!(!at(linked).is_symlink());
+        } else {
+            assert!(again.contains("is a link now"), "{again}");
+            assert!(!again.contains("make cached"), "{again}");
+        }
+    }
+}
+
+#[test]
+fn a_task_whose_outputs_could_not_be_brought_back_is_not_cached() {
+    let linked = project("echo hi > dist/a", "dist/**");
+    std::fs::create_dir_all(linked.path().join("elsewhere")).unwrap();
+    std::os::unix::fs::symlink("elsewhere", linked.path().join("dist")).unwrap();
+    let named = project(r"mkdir -p dist && cp a dist/var\\x2dlib", "dist/**");
+    for (dir, why) in [(linked, "behind the link"), (named, "holds a backslash")] {
+        for _ in 0..2 {
+            let said = run(dir.path(), &["run", "make"]);
+            assert!(said.contains(why), "{said}");
+            assert!(!said.contains("make cached"), "{said}");
+        }
+    }
+}
```
