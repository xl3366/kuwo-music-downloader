const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

// 全局状态
let currentPage = 1;
let pageSize = 10;
let totalPages = 1;
let currentKeyword = "";
let downloadTasks = [];
let downloadCurrentPage = 1;
let downloadPageSize = 10;
let downloadTotalPages = 1;
let appSettings = {
  default_download_path: "",
  default_quality: "320"
};
let currentSongs = [];
let selectedSongs = new Set();

// DOM 元素
const navBtns = document.querySelectorAll(".nav-btn");
const pages = document.querySelectorAll(".page");
const searchInput = document.getElementById("search-input");
const searchBtn = document.getElementById("search-btn");
const resultsList = document.getElementById("results-list");
const prevBtn = document.getElementById("prev-btn");
const nextBtn = document.getElementById("next-btn");
const pageLabel = document.getElementById("page-label");
const loadingEl = document.getElementById("loading");
const formatModal = document.getElementById("format-modal");
const formatListEl = document.getElementById("format-list");
const downloadTasksList = document.getElementById("download-tasks-list");
const downloadPathInput = document.getElementById("download-path");
const defaultQualitySelect = document.getElementById("default-quality");
const browsePathBtn = document.getElementById("browse-path-btn");
const saveSettingsBtn = document.getElementById("save-settings-btn");
const selectAllBtn = document.getElementById("select-all-btn");
const batchDownloadBtn = document.getElementById("batch-download-btn");
const downloadPrevBtn = document.getElementById("download-prev-btn");
const downloadNextBtn = document.getElementById("download-next-btn");
const downloadPageLabel = document.getElementById("download-page-label");

// 页面导航
navBtns.forEach(btn => {
  btn.addEventListener("click", () => {
    const targetPage = btn.dataset.page;
    switchPage(targetPage);
  });
});

function switchPage(pageName) {
  navBtns.forEach(btn => {
    btn.classList.toggle("active", btn.dataset.page === pageName);
  });
  pages.forEach(page => {
    page.classList.toggle("active", page.id === `page-${pageName}`);
  });

  // 切换到下载页面时刷新任务列表
  if (pageName === "downloads") {
    refreshDownloadTasks();
  }

  // 切换到设置页面时加载设置
  if (pageName === "settings") {
    loadSettings();
  }
}

// 搜索功能
searchBtn.addEventListener("click", () => {
  const keyword = searchInput.value.trim();
  if (keyword) {
    currentKeyword = keyword;
    currentPage = 1;
    doSearch();
  }
});

prevBtn.addEventListener("click", () => {
  if (currentPage > 1) {
    currentPage--;
    doSearch();
  }
});

nextBtn.addEventListener("click", () => {
  if (currentPage < totalPages) {
    currentPage++;
    doSearch();
  }
});

document.getElementById("close-modal").addEventListener("click", () => {
  formatModal.classList.add("hidden");
});

// 全选按钮
selectAllBtn.addEventListener("click", () => {
  const allSelected = selectedSongs.size === currentSongs.length;
  if (allSelected) {
    selectedSongs.clear();
  } else {
    currentSongs.forEach(song => selectedSongs.add(song.id));
  }
  updateCheckboxes();
  updateBatchDownloadButton();
});

// 批量下载按钮
batchDownloadBtn.addEventListener("click", async () => {
  console.log("批量下载按钮被点击");
  if (selectedSongs.size === 0) {
    alert("请先选择要下载的歌曲");
    return;
  }

  const targetBitrate = appSettings.default_quality;
  let addedCount = 0;
  let failedSongs = [];
  
  for (const songId of selectedSongs) {
    const song = currentSongs.find(s => s.id === songId);
    if (song && song.formats && song.formats.length > 0) {
      // 查找最接近目标码率的格式
      let bestFormat = song.formats[0];
      let minDiff = Math.abs(parseInt(bestFormat.bitrate) - parseInt(targetBitrate));
      
      for (const fmt of song.formats) {
        const diff = Math.abs(parseInt(fmt.bitrate) - parseInt(targetBitrate));
        if (diff < minDiff) {
          minDiff = diff;
          bestFormat = fmt;
        }
      }
      
      try {
        await invoke("download_music_background", {
          id: song.id,
          name: song.name,
          artist: song.artist,
          format: bestFormat.format,
          bitrate: bestFormat.bitrate,
          downloadPath: appSettings.default_download_path
        });
        addedCount++;
        console.log("添加成功:", song.name);
      } catch (e) {
        console.error("添加下载任务失败:", e);
        failedSongs.push(`${song.name} - ${song.artist}`);
      }
    }
  }
  
  console.log("批量下载完成，共添加:", addedCount);
  let message = `批量下载完成，成功添加 ${addedCount} 个下载任务`;
  if (failedSongs.length > 0) {
    message += `\n失败: ${failedSongs.length} 个`;
  }
  alert(message);
  selectedSongs.clear();
  updateCheckboxes();
  updateBatchDownloadButton();
});

// 下载管理分页按钮
downloadPrevBtn.addEventListener("click", () => {
  if (downloadCurrentPage > 1) {
    downloadCurrentPage--;
    renderDownloadTasks();
  }
});

downloadNextBtn.addEventListener("click", () => {
  if (downloadCurrentPage < downloadTotalPages) {
    downloadCurrentPage++;
    renderDownloadTasks();
  }
});

async function doSearch() {
  resultsList.innerHTML = "";
  loadingEl.classList.remove("hidden");
  selectedSongs.clear();
  updateBatchDownloadButton();
  
  try {
    const res = await invoke("search_music", { 
      keyword: currentKeyword, 
      page: currentPage, 
      pageSize: pageSize 
    });
    
    const total = parseInt(res.total);
    totalPages = Math.max(1, Math.ceil(total / pageSize));
    
    currentSongs = res.songs;
    updatePagination();
    renderList(res.songs);
  } catch (e) {
    alert("搜索失败: " + e);
  } finally {
    loadingEl.classList.add("hidden");
  }
}

function updatePagination() {
  pageLabel.textContent = `第 ${currentPage} 页，共 ${totalPages} 页`;
  prevBtn.disabled = currentPage <= 1;
  nextBtn.disabled = currentPage >= totalPages;
}

function renderList(songs) {
  resultsList.innerHTML = "";
  
  songs.forEach(song => {
    const li = document.createElement("li");
    li.className = "song-item";
    li.dataset.songId = song.id;
    
    const imgUrl = song.pic || "assets/music_note.png"; 
    const isSelected = selectedSongs.has(song.id);

    li.innerHTML = `
      <input type="checkbox" class="song-checkbox" data-song-id="${song.id}" ${isSelected ? 'checked' : ''}>
      <img src="${imgUrl}" class="cover-img" onerror="this.src='data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHdpZHRoPSI2MCIgaGVpZ2h0PSI2MCI+PHJlY3Qgd2lkdGg9IjEwMCUiIGhlaWdodD0iMTAwJSIgZmlsbD0iI2RkZCIvPjwvc3ZnPg=='">
      <div class="song-info">
        <div class="song-name">${song.name}</div>
        <div class="song-artist">${song.artist} - ${song.album}</div>
      </div>
      <button class="download-btn">下载</button>
    `;

    // 复选框事件
    const checkbox = li.querySelector(".song-checkbox");
    checkbox.addEventListener("change", (e) => {
      if (e.target.checked) {
        selectedSongs.add(song.id);
      } else {
        selectedSongs.delete(song.id);
      }
      updateBatchDownloadButton();
    });

    li.querySelector(".download-btn").addEventListener("click", () => {
      showDownloadOptions(song);
    });

    resultsList.appendChild(li);
  });
}

function updateCheckboxes() {
  const checkboxes = document.querySelectorAll(".song-checkbox");
  checkboxes.forEach(checkbox => {
    const songId = checkbox.dataset.songId;
    checkbox.checked = selectedSongs.has(songId);
  });
}

function updateBatchDownloadButton() {
  batchDownloadBtn.disabled = selectedSongs.size === 0;
}

function showDownloadOptions(song) {
  formatListEl.innerHTML = "";
  if (!song.formats || song.formats.length === 0) {
    alert("没有可用的下载格式");
    return;
  }

  song.formats.forEach(fmt => {
    const li = document.createElement("li");
    li.textContent = fmt.display;
    li.addEventListener("click", () => {
      formatModal.classList.add("hidden");
      startDownloadBackground(song, fmt);
    });
    formatListEl.appendChild(li);
  });

  formatModal.classList.remove("hidden");
}

async function startDownloadBackground(song, fmt, showNotification = true) {
  console.log("开始下载:", song.name, showNotification);
  try {
    await invoke("download_music_background", {
      id: song.id,
      name: song.name,
      artist: song.artist,
      format: fmt.format,
      bitrate: fmt.bitrate,
      downloadPath: appSettings.default_download_path
    });
    console.log("下载调用成功");
    if (showNotification) {
      console.log("准备显示提示");
      alert(`已添加到下载队列: ${song.name} - ${song.artist}`);
      console.log("提示已显示");
    }
  } catch (e) {
    console.error("下载调用失败:", e);
    if (showNotification) {
      alert(`添加下载任务失败: ${song.name} - ${song.artist}`);
    }
  }
}

// 下载任务管理
async function refreshDownloadTasks() {
  try {
    const tasks = await invoke("get_download_tasks");
    downloadTasks = tasks;
    downloadCurrentPage = 1; // 重置到第一页
    renderDownloadTasks();
  } catch (e) {
    console.error("获取下载任务失败:", e);
  }
}

function renderDownloadTasks() {
  downloadTasksList.innerHTML = "";
  
  if (downloadTasks.length === 0) {
    downloadTasksList.innerHTML = "<li style='text-align:center; padding:20px; color:#666;'>暂无下载任务</li>";
    downloadPageLabel.textContent = "第 1 页，共 1 页";
    downloadPrevBtn.disabled = true;
    downloadNextBtn.disabled = true;
    return;
  }

  // 按创建时间戳倒序排序，最新的任务在前面
  const sortedTasks = [...downloadTasks].sort((a, b) => b.created_at - a.created_at);
  
  // 计算分页
  downloadTotalPages = Math.max(1, Math.ceil(sortedTasks.length / downloadPageSize));
  const startIndex = (downloadCurrentPage - 1) * downloadPageSize;
  const endIndex = startIndex + downloadPageSize;
  const pageTasks = sortedTasks.slice(startIndex, endIndex);

  pageTasks.forEach(task => {
    const li = document.createElement("li");
    li.className = "download-task-item";
    
    const statusClass = task.status;
    const statusText = {
      "pending": "等待中",
      "downloading": "下载中",
      "completed": "已完成",
      "failed": "失败",
      "cancelled": "已取消"
    }[task.status] || task.status;

    li.innerHTML = `
      <div class="task-header">
        <div class="task-info">
          <div class="task-name">${task.name} - ${task.artist}</div>
          <div class="task-meta">${task.format.toUpperCase()} ${task.bitrate}Kbps</div>
        </div>
        <span class="task-status ${statusClass}">${statusText}</span>
      </div>
      <div class="task-progress">
        <div class="task-progress-bar" style="width: ${task.progress}%"></div>
      </div>
      <div style="margin-top:3px; font-size:11px; color:#666;">${task.progress.toFixed(1)}%</div>
      ${task.error ? `<div style="margin-top:3px; font-size:11px; color:#f44336;">错误: ${task.error}</div>` : ''}
      <div class="task-actions">
        ${task.status === "downloading" || task.status === "pending" ? 
          `<button class="cancel-btn" data-task-id="${task.id}">取消</button>` : ''}
      </div>
    `;

    // 取消按钮事件
    const cancelBtn = li.querySelector(".cancel-btn");
    if (cancelBtn) {
      cancelBtn.addEventListener("click", () => {
        cancelDownload(task.id);
      });
    }

    downloadTasksList.appendChild(li);
  });

  // 更新分页信息
  downloadPageLabel.textContent = `第 ${downloadCurrentPage} 页，共 ${downloadTotalPages} 页`;
  downloadPrevBtn.disabled = downloadCurrentPage <= 1;
  downloadNextBtn.disabled = downloadCurrentPage >= downloadTotalPages;
}

async function cancelDownload(taskId) {
  try {
    await invoke("cancel_download", { taskId });
    await refreshDownloadTasks();
  } catch (e) {
    alert("取消下载失败: " + e);
  }
}

// 监听下载进度事件
listen("download-progress", (event) => {
  const { task_id, progress } = event.payload;
  // 更新本地任务状态
  const task = downloadTasks.find(t => t.id === task_id);
  if (task) {
    task.progress = progress;
    if (progress >= 100) {
      task.status = "completed";
    }
    // 如果当前在下载页面，重新渲染
    const downloadsPage = document.getElementById("page-downloads");
    if (downloadsPage && !downloadsPage.classList.contains("hidden")) {
      renderDownloadTasks();
    }
  }
});

// 监听任务添加事件
listen("download-task-added", (event) => {
  const task = event.payload;
  downloadTasks.push(task);
  // 如果当前在下载页面，重新渲染
  const downloadsPage = document.getElementById("page-downloads");
  if (downloadsPage && !downloadsPage.classList.contains("hidden")) {
    renderDownloadTasks();
  }
});

// 设置功能
async function loadSettings() {
  try {
    const settings = await invoke("get_settings");
    appSettings = settings;
    downloadPathInput.value = settings.default_download_path;
    defaultQualitySelect.value = settings.default_quality;
  } catch (e) {
    console.error("加载设置失败:", e);
  }
}

saveSettingsBtn.addEventListener("click", async () => {
  try {
    const newSettings = {
      default_download_path: downloadPathInput.value.trim(),
      default_quality: defaultQualitySelect.value
    };
    
    await invoke("save_settings", { settings: newSettings });
    appSettings = newSettings;
    alert("设置已保存");
  } catch (e) {
    alert("保存设置失败: " + e);
  }
});

// 浏览路径按钮
browsePathBtn.addEventListener("click", async () => {
  try {
    console.log("点击浏览按钮");
    
    if (!window.__TAURI__) {
      alert("Tauri API 不可用");
      return;
    }
    
    // 使用 dialog API
    const result = await window.__TAURI__.dialog.open({
      directory: true,
      multiple: false,
      title: "选择下载目录"
    });
    
    console.log("选择结果:", result);
    
    if (result && typeof result === 'string') {
      downloadPathInput.value = result;
    }
  } catch (e) {
    console.error("选择目录失败:", e);
    alert("选择目录失败: " + e);
  }
});

// 初始化
loadSettings().catch(console.error);