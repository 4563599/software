package com.demo.cases

import android.content.Context
import android.graphics.*
import android.view.MotionEvent
import android.view.View
import android.widget.ImageView
import com.demo.*
import java.io.File

/**
 * A37 大图加载、Bitmap 占多少内存
 * 场景：相册里一张 4000×3000 的照片，要显示在一个小格子里。文件才几百 KB，为什么内存会爆？
 */
class A37_BigImages : CasePage() {
    private val photo by lazy { File(requireContext().cacheDir, "photo.jpg") }
    private val poster by lazy { File(requireContext().cacheDir, "poster.jpg") }

    /** 长图：只解码看得见的那一块 */
    inner class LongImage(context: Context, file: File) : View(context) {
        private val decoder = @Suppress("DEPRECATION") BitmapRegionDecoder.newInstance(file.path, false)!!
        private var top = 0; private var downY = 0f
        private val area = Rect(); private var bitmap: Bitmap? = null
        val bytes get() = bitmap?.allocationByteCount ?: 0
        override fun onDraw(canvas: Canvas) {
            val scale = decoder.width / width.toFloat()
            top = top.coerceIn(0, decoder.height - (height * scale).toInt())
            area.set(0, top, decoder.width, top + (height * scale).toInt())
            // ⑤ 关键：只解码看得见的这一块；inBitmap 重复用上一次的内存
            bitmap = decoder.decodeRegion(area, BitmapFactory.Options().apply { inMutable = true; inBitmap = bitmap })
            canvas.drawBitmap(bitmap!!, null, Rect(0, 0, width, height), null)
        }
        override fun onTouchEvent(event: MotionEvent): Boolean {
            parent.requestDisallowInterceptTouchEvent(true)
            if (event.actionMasked == 0) downY = event.y
            top += ((downY - event.y) * decoder.width / width).toInt(); downY = event.y
            invalidate()
            return true
        }
    }

    override fun build() {
        val image = ImageView(requireContext()).apply { background = round(-1) }
        add(image, 120)
        val bars = bars()
        fun load(name: String, color: Int, options: BitmapFactory.Options) = work {
            val start = System.nanoTime()
            val bitmap = BitmapFactory.decodeFile(photo.path, options)!!
            val ms = (System.nanoTime() - start) / 1_000_000
            val mb = bitmap.allocationByteCount / 1048576.0
            ui { image.setImageBitmap(bitmap); bars.put(name, mb, "%d×%d，%.1f MB".format(bitmap.width, bitmap.height, mb), color) }
            log("$name：${bitmap.width} × ${bitmap.height} × ${if (bitmap.config == Bitmap.Config.RGB_565) 2 else 4} 字节 = %.1f MB，解码 $ms 毫秒".format(mb))
        }

        // ① 直接加载原图：占得最多
        buttons("直接加载原图" to { load("原图", C.red, BitmapFactory.Options()) },
            "按控件大小加载" to {
                // ② 关键 1：先只看尺寸，不占内存
                val options = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                BitmapFactory.decodeFile(photo.path, options)
                var sample = 1
                while (options.outWidth / (sample * 2) >= image.width && options.outHeight / (sample * 2) >= image.height) sample *= 2
                log("原图 ${options.outWidth}×${options.outHeight}，控件 ${image.width}×${image.height}，所以缩小 $sample 倍")
                // ③ 关键 2：宽高各缩小几倍，内存就小几的平方倍
                load("缩小 $sample 倍", C.green, BitmapFactory.Options().apply { inSampleSize = sample })
            },
            // ④ 换一种颜色格式：每个点 2 个字节，不能透明
            "RGB_565" to { load("RGB_565", C.orange, BitmapFactory.Options().apply { inPreferredConfig = Bitmap.Config.RGB_565 }) })
        text("占多少内存 = 宽 × 高 × 每个点几个字节，和文件大小没关系。放进 drawable 文件夹的图，还要乘上（手机密度 ÷ 文件夹密度）的平方，放错文件夹就会变大。")

        title("压缩文件 ≠ 省内存")
        buttons("质量 100、50、10 各存一次" to { work {
            val bitmap = BitmapFactory.decodeFile(photo.path, BitmapFactory.Options().apply { inSampleSize = 4 })!!
            // ⑥ 文件压得越小，加载进来占的内存还是一样
            for (quality in listOf(100, 50, 10)) {
                val file = File(requireContext().cacheDir, "q$quality.jpg")
                file.outputStream().use { bitmap.compress(Bitmap.CompressFormat.JPEG, quality, it) }
                val again = BitmapFactory.decodeFile(file.path)!!
                log("质量 $quality：文件 ${file.length() / 1024} KB，加载进来还是 ${again.allocationByteCount / 1024} KB")
            }
        } })

        title("超长图：上下拖着看")
        val holder = android.widget.FrameLayout(requireContext()).apply { background = round(-1) }
        add(holder, 180)
        work {
            if (!photo.exists()) photo.outputStream().use { LocalServer.photo(4000, 3000).apply { compress(Bitmap.CompressFormat.JPEG, 85, it); recycle() } }
            if (!poster.exists()) poster.outputStream().use { LocalServer.photo(1080, 9000).apply { val pen = Paint().apply { textSize = 60f; color = -1 }; for (i in 0..17) Canvas(this).drawText("第 ${i * 500} 行", 40f, i * 500 + 80f, pen); compress(Bitmap.CompressFormat.JPEG, 85, it); recycle() } }
            log("照片文件只有 ${photo.length() / 1024} KB")
            ui { val long = LongImage(requireContext(), poster); holder.addView(long); long.post { long.post { log("长图 1080×9000，全部加载要 ${1080 * 9000 * 4 / 1048576} MB；只加载看得见的，%.1f MB".format(long.bytes / 1048576.0)) } } }
        }
    }
}
