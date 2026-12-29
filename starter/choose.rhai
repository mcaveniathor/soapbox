// Keeps the files for what was asked for.
if variable::get("dimensions") == "2D" {
    file::rename("src/scene_2d.rs", "src/scene.rs");
    file::delete("src/scene_3d.rs");
} else {
    file::rename("src/scene_3d.rs", "src/scene.rs");
    file::delete("src/scene_2d.rs");
}
if !variable::get("steam") {
    file::delete("tools/steampipe");
}
if !variable::get("online") {
    file::delete("src/lib.rs");
    file::delete("src/rules.rs");
    file::delete("src/controls.rs");
    file::delete("src/bin");
    file::delete("tests");
    file::delete("tools/Dockerfile");
    file::delete("tools/server.service");
    if variable::get("steam") {
        file::delete("tools/steampipe/server_build.vdf");
    }
}
if !variable::get("web") {
    file::delete("tools/web.sh");
    file::delete("web");
}
file::delete("choose.rhai");
