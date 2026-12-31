package com.demo.cases

import android.graphics.*
import android.graphics.drawable.Animatable
import android.graphics.drawable.BitmapDrawable
import android.os.Build
import android.widget.ImageView
import androidx.appcompat.content.res.AppCompatResources
import com.demo.*
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer

/**
 * A38 webp、svg、GIF
 * 场景：同一张图存成不同格式，谁更小？图标放大之后，谁还清楚？
 */
class A38_ImageFormats : CasePage() {
    @Suppress("DEPRECATION")
    override fun build() {
        title("同一张照片，存成四种格式")
        val sizes = bars()
        buttons("存一遍" to { work {
            val photo = LocalServer.photo(1200, 800)
            fun save(name: String, format: Bitmap.CompressFormat, quality: Int, color: Int) {
                val start = System.nanoTime()
                val size = ByteArrayOutputStream().also { photo.compress(format, quality, it) }.size() / 1024.0
                val ms = (System.nanoTime() - start) / 1_000_000
                ui { sizes.put(name, size, "%.0f KB（存了 %d 毫秒）".format(size, ms), color) }
            }
            // ① 同一张照片，存四次，比大小
            save("PNG 无损", Bitmap.CompressFormat.PNG, 100, C.red)
            if (Build.VERSION.SDK_INT >= 30) save("WebP 无损", Bitmap.CompressFormat.WEBP_LOSSLESS, 100, C.orange)
            save("JPG 质量 80", Bitmap.CompressFormat.JPEG, 80, C.blue)
            save("WebP 质量 80", if (Build.VERSION.SDK_INT >= 30) Bitmap.CompressFormat.WEBP_LOSSY else Bitmap.CompressFormat.WEBP, 80, C.green)
            log("WebP 又小又能透明，缺点是压缩慢。Android Studio 里右键图片，选 Convert to WebP 就能转")
        } })

        title("放大 8 倍：位图和矢量图")
        val vector = AppCompatResources.getDrawable(requireContext(), R.drawable.a38_bolt)!!
        // 按 24 像素存成位图
        val small = Bitmap.createBitmap(24, 24, Bitmap.Config.ARGB_8888).also { vector.setBounds(0, 0, 24, 24); vector.draw(Canvas(it)) }
        // ② 放大 8 倍，位图会糊
        compare("24 像素的 PNG", ImageView(context).apply { setImageDrawable(BitmapDrawable(resources, small)); scaleType = ImageView.ScaleType.FIT_CENTER },
            // ③ 放大 8 倍，矢量图还清楚
            "SVG 转的矢量图", ImageView(context).apply { setImageDrawable(AppCompatResources.getDrawable(context, R.drawable.a38_bolt)) }, 130)
        text("svg 存的是“怎么画”，不是一个个点，所以多大都清楚，一份文件就够。Android 不能直接用 svg，要先转成 VectorDrawable。形状复杂的（照片、插画）不适合，每次画都要算。")

        title("GIF")
        val gif = ImageView(requireContext()).apply { background = round(-1) }
        add(gif, 90)
        val data = requireContext().assets.open("a38_loading.gif").readBytes()
        buttons("播放" to {
            if (Build.VERSION.SDK_INT >= 28) {
                // ④ 关键：Android 9 起系统自带，不会把每一帧都放进内存
                val drawable = ImageDecoder.decodeDrawable(ImageDecoder.createSource(ByteBuffer.wrap(data)))
                gif.setImageDrawable(drawable); (drawable as Animatable).start()
                log("GIF 文件 ${data.size / 1024} KB，${drawable.intrinsicWidth}×${drawable.intrinsicHeight}")
                log("要是把 24 帧全变成 Bitmap：${drawable.intrinsicWidth * drawable.intrinsicHeight * 4 * 24 / 1024} KB")
            } else log("旧系统用 Glide 或 android-gif-drawable")
        }, "停" to { (gif.drawable as? Animatable)?.stop() })
        text("Glide 也能放 GIF，但它在 Java 层一帧帧解码，图多了会卡。更好的选择：动图用动态 WebP，动画用 Lottie，长的用视频。")
    }
}
