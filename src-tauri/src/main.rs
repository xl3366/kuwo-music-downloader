#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};
use futures_util::StreamExt;
use reqwest::header::USER_AGENT;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, Window};

// --- 数据结构 ---

#[derive(Serialize, Deserialize, Debug)]
struct Song {
    id: String,
    name: String,
    artist: String,
    album: String,
    pic: String,
    formats: Vec<MusicFormat>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
struct MusicFormat {
    format: String,
    bitrate: String,
    display: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
struct DownloadTask {
    id: String,
    song_id: String,
    name: String,
    artist: String,
    format: String,
    bitrate: String,
    status: String, // "pending", "downloading", "completed", "failed"
    progress: f64,
    error: Option<String>,
    created_at: i64, // 创建时间戳
}

#[derive(Serialize, Deserialize, Debug, Clone)]
struct AppSettings {
    default_download_path: String,
    default_quality: String,
}

// --- 辅助函数 ---

fn parse_minfo(minfo: &str) -> Vec<MusicFormat> {
    let mut formats = Vec::new();
    let items: Vec<&str> = minfo.split(';').collect();

    for item in items {
        let parts: Vec<&str> = item.split(',').collect();
        let mut fmt = String::new();
        let mut bitrate = String::new();

        for part in parts {
            if let Some((k, v)) = part.split_once(':') {
                match k.trim() {
                    "format" => fmt = v.trim().to_string(),
                    "bitrate" => bitrate = v.trim().to_string(),
                    _ => {}
                }
            }
        }

        if !fmt.is_empty() && !bitrate.is_empty() {
            if fmt == "ogg" && bitrate == "300" { continue; }
            let display = if fmt == "flac" {
                format!("FLAC 无损 {}Kbps", bitrate)
            } else {
                format!("{} {}Kbps", fmt.to_uppercase(), bitrate)
            };
            formats.push(MusicFormat {
                format: fmt,
                bitrate,
                display,
            });
        }
    }
    formats
}

// --- Tauri Commands ---

#[tauri::command]
async fn get_settings(app: AppHandle) -> Result<AppSettings, String> {
    let store_path = app.path().app_data_dir()
        .unwrap_or_else(|_| std::path::PathBuf::from("."))
        .join("settings.json");
    
    let store = tauri_plugin_store::StoreBuilder::new(&app, store_path).build()
        .map_err(|e| e.to_string())?;

    let default_path = store
        .get("default_download_path")
        .and_then(|v| v.as_str().map(|s| s.to_string()))
        .unwrap_or_else(|| {
            directories::UserDirs::new()
                .and_then(|d| d.download_dir().map(|p| p.join("KuWoMusic").to_string_lossy().to_string()))
                .unwrap_or("./downloads".to_string())
        });

    let default_quality = store
        .get("default_quality")
        .and_then(|v| v.as_str().map(|s| s.to_string()))
        .unwrap_or_else(|| "mp3".to_string());

    Ok(AppSettings {
        default_download_path: default_path,
        default_quality,
    })
}

#[tauri::command]
async fn save_settings(
    app: AppHandle,
    settings: AppSettings,
) -> Result<(), String> {
    let store_path = app.path().app_data_dir()
        .unwrap_or_else(|_| std::path::PathBuf::from("."))
        .join("settings.json");
    
    let store = tauri_plugin_store::StoreBuilder::new(&app, store_path).build()
        .map_err(|e| e.to_string())?;
    
    store.set("default_download_path", serde_json::json!(settings.default_download_path));
    store.set("default_quality", serde_json::json!(settings.default_quality));
    store.save().map_err(|e: tauri_plugin_store::Error| e.to_string())?;
    Ok(())
}

#[tauri::command]
async fn search_music(keyword: String, page: u32, page_size: u32) -> Result<serde_json::Value, String> {
    let url = format!(
        "http://search.kuwo.cn/r.s?user=&idfa=&openudid=&uuid=&prod=kwplayer_mc_1.7.0&corp=kuwo&source=kwplayer_mc_1.7.0&uid=&ver=kwplayer_mc_1.7.0&loginid=0&client=kt&cluster=0&strategy=2012&ver=mbox&show_copyright_off=1&encoding=utf8&rformat=json&mobi=1&vipver=1&pn={}&rn={}&all={}&ft=music",
        page - 1, page_size, keyword
    );

    let client = reqwest::Client::new();
    let resp = client.get(&url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .text()
        .await
        .map_err(|e| e.to_string())?;

    // 尝试解析非标 JSON
    let json: serde_json::Value = serde_json::from_str(&resp).map_err(|e| format!("解析失败: {}", e))?;
    
    let mut songs = Vec::new();
    let total = json["TOTAL"].as_str().unwrap_or("0").parse::<u32>().unwrap_or(0);

    if let Some(abslist) = json["abslist"].as_array() {
        for item in abslist {
            let id = item["DC_TARGETID"].as_str().unwrap_or("").to_string();
            let name = item["NAME"].as_str().unwrap_or("未知歌曲").to_string();
            let artist = item["ARTIST"].as_str().unwrap_or("未知歌手").to_string();
            let album = item["ALBUM"].as_str().unwrap_or("未知专辑").to_string();
            
            let pic_short = item["web_albumpic_short"].as_str().unwrap_or("");
            let artist_pic_short = item["web_artistpic_short"].as_str().unwrap_or("");
            
            let pic = if !pic_short.is_empty() {
                format!("https://img2.kuwo.cn/star/albumcover/{}", pic_short)
            } else if !artist_pic_short.is_empty() {
                format!("https://img1.kuwo.cn/star/starheads/{}", artist_pic_short)
            } else {
                String::new()
            };

            let minfo = item["MINFO"].as_str().unwrap_or("");
            let formats = parse_minfo(minfo);

            songs.push(Song { id, name, artist, album, pic, formats });
        }
    }

    Ok(serde_json::json!({ "total": total, "songs": songs }))
}

#[tauri::command]
async fn download_music(
    window: Window, 
    id: String, 
    name: String, 
    artist: String, 
    format: String, 
    bitrate: String
) -> Result<String, String> {
    let client = reqwest::Client::new();

    let br_param = format!("{}k{}", bitrate, format.to_lowercase());
    let url_api = format!(
        "http://mobi.kuwo.cn/mobi.s?f=web&user=0&source=kwplayer_ar_8.5.5.0_apk_keluze.apk&type=convert_url2_for_car&br={}&rid={}&format={}",
        br_param, id, format
    );

    let info_resp = client.get(&url_api)
        .header(USER_AGENT, "okhttp/3.10.0")
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json::<serde_json::Value>()
        .await
        .map_err(|e| e.to_string())?;

    if info_resp["code"].as_i64().unwrap_or(0) != 200 {
        return Err("获取下载地址失败".to_string());
    }

    let download_url = info_resp["data"]["url"].as_str().ok_or("未找到下载 URL")?;

    let user_dirs = directories::UserDirs::new().ok_or("无法获取用户目录")?;
    
    // === 修复的核心部分 ===
    // Path::new("./") 创建的是一个静态引用的 Path，不会因为临时变量被丢弃而报错
    let download_dir = user_dirs.download_dir().unwrap_or(Path::new("./"));
    let save_dir = download_dir.join("KuWoMusic");
    
    if !save_dir.exists() {
        std::fs::create_dir_all(&save_dir).map_err(|e| e.to_string())?;
    }

    let safe_name = sanitize_filename::sanitize(format!("{} - {}", name, artist));
    let file_path = save_dir.join(format!("{}.{}", safe_name, format));

    // 移除了不必要的 mut
    let response = client.get(download_url).send().await.map_err(|e| e.to_string())?;
    let total_size = response.content_length().unwrap_or(0);
    
    let mut file = File::create(&file_path).map_err(|e| e.to_string())?;
    let mut stream = response.bytes_stream();
    let mut downloaded: u64 = 0;

    while let Some(item) = stream.next().await {
        let chunk = item.map_err(|e| e.to_string())?;
        file.write_all(&chunk).map_err(|e| e.to_string())?;
        
        downloaded += chunk.len() as u64;
        if total_size > 0 {
            let progress = (downloaded as f64 / total_size as f64) * 100.0;
            window.emit("download-progress", progress).unwrap_or(());
        }
    }

    Ok(format!("下载完成: {:?}", file_path))
}

#[tauri::command]
async fn get_download_tasks(
    state: tauri::State<'_, Arc<Mutex<HashMap<String, DownloadTask>>>>,
) -> Result<Vec<DownloadTask>, String> {
    let tasks = state.lock().map_err(|e: std::sync::PoisonError<std::sync::MutexGuard<HashMap<String, DownloadTask>>>| e.to_string())?;
    Ok(tasks.values().cloned().collect())
}

#[tauri::command]
async fn cancel_download(
    task_id: String,
    state: tauri::State<'_, Arc<Mutex<HashMap<String, DownloadTask>>>>,
) -> Result<(), String> {
    let mut tasks = state.lock().map_err(|e: std::sync::PoisonError<std::sync::MutexGuard<HashMap<String, DownloadTask>>>| e.to_string())?;
    if let Some(task) = tasks.get_mut(&task_id) {
        task.status = "cancelled".to_string();
        task.error = Some("用户取消".to_string());
    }
    Ok(())
}

async fn perform_download(
    window: Window,
    task: DownloadTask,
    tasks: Arc<Mutex<HashMap<String, DownloadTask>>>,
    download_path: String,
) -> Result<String, String> {
    let client = reqwest::Client::new();

    let br_param = format!("{}k{}", task.bitrate, task.format.to_lowercase());
    let url_api = format!(
        "http://mobi.kuwo.cn/mobi.s?f=web&user=0&source=kwplayer_ar_8.5.5.0_apk_keluze.apk&type=convert_url2_for_car&br={}&rid={}&format={}",
        br_param, task.song_id, task.format
    );

    // 更新状态为下载中
    {
        let mut tasks_guard = tasks.lock().map_err(|e: std::sync::PoisonError<std::sync::MutexGuard<HashMap<String, DownloadTask>>>| e.to_string())?;
        if let Some(t) = tasks_guard.get_mut(&task.id) {
            t.status = "downloading".to_string();
        }
    }

    let info_resp = client.get(&url_api)
        .header(USER_AGENT, "okhttp/3.10.0")
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json::<serde_json::Value>()
        .await
        .map_err(|e| e.to_string())?;

    if info_resp["code"].as_i64().unwrap_or(0) != 200 {
        let mut tasks_guard = tasks.lock().map_err(|e: std::sync::PoisonError<std::sync::MutexGuard<HashMap<String, DownloadTask>>>| e.to_string())?;
        if let Some(t) = tasks_guard.get_mut(&task.id) {
            t.status = "failed".to_string();
            t.error = Some("获取下载地址失败".to_string());
        }
        return Err("获取下载地址失败".to_string());
    }

    let download_url = info_resp["data"]["url"].as_str().ok_or("未找到下载 URL")?;

    let save_dir = Path::new(&download_path);
    if !save_dir.exists() {
        std::fs::create_dir_all(save_dir).map_err(|e| e.to_string())?;
    }

    let safe_name = sanitize_filename::sanitize(format!("{} - {}", task.name, task.artist));
    let file_path = save_dir.join(format!("{}.{}", safe_name, task.format));

    let response = client.get(download_url).send().await.map_err(|e| e.to_string())?;
    let total_size = response.content_length().unwrap_or(0);

    let mut file = File::create(&file_path).map_err(|e| e.to_string())?;
    let mut stream = response.bytes_stream();
    let mut downloaded: u64 = 0;

    while let Some(item) = stream.next().await {
        // 检查是否被取消
        {
            let tasks_guard = tasks.lock().map_err(|e: std::sync::PoisonError<std::sync::MutexGuard<HashMap<String, DownloadTask>>>| e.to_string())?;
            if let Some(t) = tasks_guard.get(&task.id) {
                if t.status == "cancelled" {
                    return Err("下载已取消".to_string());
                }
            }
        }

        let chunk = item.map_err(|e| e.to_string())?;
        file.write_all(&chunk).map_err(|e| e.to_string())?;

        downloaded += chunk.len() as u64;
        let progress = if total_size > 0 {
            (downloaded as f64 / total_size as f64) * 100.0
        } else {
            0.0
        };

        // 更新进度
        {
            let mut tasks_guard = tasks.lock().map_err(|e: std::sync::PoisonError<std::sync::MutexGuard<HashMap<String, DownloadTask>>>| e.to_string())?;
            if let Some(t) = tasks_guard.get_mut(&task.id) {
                t.progress = progress;
            }
        }

        window.emit("download-progress", serde_json::json!({
            "task_id": task.id,
            "progress": progress
        })).unwrap_or(());
    }

    // 标记完成
    {
        let mut tasks_guard = tasks.lock().map_err(|e: std::sync::PoisonError<std::sync::MutexGuard<HashMap<String, DownloadTask>>>| e.to_string())?;
        if let Some(t) = tasks_guard.get_mut(&task.id) {
            t.status = "completed".to_string();
            t.progress = 100.0;
        }
    }

    window.emit("download-progress", serde_json::json!({
        "task_id": task.id,
        "progress": 100.0
    })).unwrap_or(());

    Ok(format!("下载完成: {:?}", file_path))
}

#[tauri::command]
async fn download_music_background(
    window: Window,
    state: tauri::State<'_, Arc<Mutex<HashMap<String, DownloadTask>>>>,
    id: String,
    name: String,
    artist: String,
    format: String,
    bitrate: String,
    download_path: String,
) -> Result<String, String> {
    let task_id = format!("{}_{}", id, std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs());

    let task = DownloadTask {
        id: task_id.clone(),
        song_id: id,
        name: name.clone(),
        artist: artist.clone(),
        format: format.clone(),
        bitrate: bitrate.clone(),
        status: "pending".to_string(),
        progress: 0.0,
        error: None,
        created_at: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64,
    };

    // 添加到任务列表
    {
        let mut tasks = state.lock().map_err(|e: std::sync::PoisonError<std::sync::MutexGuard<HashMap<String, DownloadTask>>>| e.to_string())?;
        tasks.insert(task_id.clone(), task.clone());
    }

    window.emit("download-task-added", &task).unwrap_or(());

    // 后台下载
    let tasks_clone = Arc::clone(state.inner());
    let window_clone = window.clone();
    let task_clone = task.clone();
    let path_clone = download_path.clone();
    let task_id_clone = task_id.clone();

    tokio::spawn(async move {
        let result = perform_download(window_clone, task_clone, Arc::clone(&tasks_clone), path_clone).await;
        if let Err(e) = result {
            let mut tasks = tasks_clone.lock().unwrap();
            if let Some(t) = tasks.get_mut(&task_id_clone) {
                t.status = "failed".to_string();
                t.error = Some(e);
            }
        }
    });

    Ok(task_id)
}

fn main() {
    let tasks: Arc<Mutex<HashMap<String, DownloadTask>>> = Arc::new(Mutex::new(HashMap::new()));

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .manage(tasks)
        .invoke_handler(tauri::generate_handler![
            search_music,
            download_music,
            get_settings,
            save_settings,
            download_music_background,
            get_download_tasks,
            cancel_download
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}