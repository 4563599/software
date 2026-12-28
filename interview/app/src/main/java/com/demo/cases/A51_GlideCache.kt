package com.demo.cases

import android.graphics.drawable.Drawable
import android.widget.ImageView
import com.bumptech.glide.Glide
import com.bumptech.glide.load.DataSource
import com.bumptech.glide.load.engine.DiskCacheStrategy
import com.bumptech.glide.load.engine.GlideException
import com.bumptech.glide.request.RequestListener
import com.bumptech.glide.request.target.Target
import com.demo.*

/**
 * A51 Glide 的缓存
 * 场景：同一张网络图片，加载五次，每次是从哪里拿到的，用了多久？
 */
class A51_GlideCache : CasePage() {
    private var startedAt = 0L

    override fun build() {
        val image = ImageView(requireContext()).apply { background = round(-1) }
        add(image, 130)
        val bars = bars()
        val url = LocalServer.start() + "/image"
        // 关键：传 Fragment，页面关了会自动取消加载
        val glide = Glide.with(this)

        fun load(name: String, size: Int = 600) {
            startedAt = System.nanoTime()
            glide.load(url).override(size, size * 2 / 3).diskCacheStrategy(DiskCacheStrategy.ALL)
                .listener(object : RequestListener<Drawable> {
                    override fun onLoadFailed(e: GlideException?, model: Any?, target: Target<Drawable>, first: Boolean): Boolean { bad("失败：${e?.rootCauses?.firstOrNull()?.message}"); return false }
                    override fun onResourceReady(resource: Drawable, model: Any, target: Target<Drawable>?, from: DataSource, first: Boolean): Boolean {
                        val ms = (System.nanoTime() - startedAt) / 1e6
                        val where = when (from) { DataSource.REMOTE -> "网络"; DataSource.DATA_DISK_CACHE -> "磁盘里的原图"; DataSource.RESOURCE_DISK_CACHE -> "磁盘里裁好的图"; DataSource.MEMORY_CACHE -> "内存"; else -> "本地" }
                        log("$name：来自$where，%.1f 毫秒".format(ms))
                        bars.put(where, ms, "%.1f 毫秒".format(ms), when (from) { DataSource.REMOTE -> C.red; DataSource.MEMORY_CACHE -> C.green; else -> C.orange })
                        return false
                    }
                }).into(image)
        }

        // ① 什么都没有：去网上下载
        buttons("1. 全部清空，再加载" to { glide.clear(image); Glide.get(requireContext()).clearMemory(); work { Glide.get(requireContext()).clearDiskCache(); ui { load("什么都没有") } } },
            // ② 内存里有：几乎不用时间
            "2. 再加载一次" to { load("内存里有") },
            // ③ 内存清掉了：从磁盘里拿
            "3. 清掉内存，再加载" to { glide.clear(image); Glide.get(requireContext()).clearMemory(); load("只剩磁盘") },
            // ④ 换了大小：内存里那张用不上，要重新裁
            "4. 换个大小加载" to { glide.clear(image); load("换了大小", (200..590).random()) })
        text("按 1、2、3、4 的顺序点。\n\n找的顺序：正在显示的图（弱引用）→ 内存 LruCache → 磁盘里裁好的 → 磁盘里的原图 → 网络。\n缓存的 key 不只是网址，还有宽高、变换这些，所以换了大小，内存里那张就用不上了。\n\n服务器在 App 里，每次故意等 300 毫秒，模拟网络。")
        load("刚打开")
    }
}
