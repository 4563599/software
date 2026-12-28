package com.demo.cases

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.SurfaceTexture
import android.os.SystemClock
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.TextureView
import android.view.View
import com.demo.*
import kotlin.math.abs
import kotlin.math.sin

/**
 * A30 View、SurfaceView、TextureView
 * 场景：视频画面要不停地刷新。把主线程卡住 2 秒，谁还在动？
 */
class A30_SurfaceViews : CasePage() {
    private fun ball(canvas: Canvas, paint: Paint, color: Int) {
        canvas.drawColor(Color.WHITE)
        paint.color = color
        val at = abs(sin(SystemClock.uptimeMillis() / 400.0)).toFloat()
        canvas.drawCircle(20f.dp + (canvas.width - 40f.dp) * at, canvas.height / 2f, 14f.dp, paint)
    }

    // ① 普通 View：在主线程画
    inner class PlainView(context: Context) : View(context) { private val paint = Paint(1); var frames = 0; override fun onDraw(canvas: Canvas) { ball(canvas, paint, C.red); frames++; postInvalidateOnAnimation() } }

    /** ② SurfaceView：自己有一块画布，在自己的线程里画 */
    inner class VideoSurface(context: Context) : SurfaceView(context), SurfaceHolder.Callback {
        @Volatile private var running = false; @Volatile var frames = 0
        init { holder.addCallback(this) }
        override fun surfaceCreated(holder: SurfaceHolder) {
            running = true
            // 关键：在子线程里画
            Thread { val paint = Paint(1); while (running) { val canvas = holder.lockCanvas() ?: break; try { ball(canvas, paint, C.green) } finally { try { holder.unlockCanvasAndPost(canvas) } catch (_: IllegalStateException) {} }; frames++; Thread.sleep(14) } }.start()
        }
        override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {}
        // 关键：画布没了就要停，不然崩
        override fun surfaceDestroyed(holder: SurfaceHolder) { running = false }
    }

    // ③ TextureView：也在子线程画，但要主线程合到界面上
    inner class VideoTexture(context: Context) : TextureView(context), TextureView.SurfaceTextureListener {
        @Volatile private var running = false; @Volatile var frames = 0
        init { surfaceTextureListener = this }
        override fun onSurfaceTextureAvailable(texture: SurfaceTexture, width: Int, height: Int) { running = true; Thread { val paint = Paint(1); while (running) { val canvas = lockCanvas() ?: break; ball(canvas, paint, C.blue); unlockCanvasAndPost(canvas); frames++; Thread.sleep(14) } }.start() }
        override fun onSurfaceTextureSizeChanged(texture: SurfaceTexture, width: Int, height: Int) {}
        override fun onSurfaceTextureDestroyed(texture: SurfaceTexture): Boolean { running = false; return true }
        override fun onSurfaceTextureUpdated(texture: SurfaceTexture) {}
    }

    override fun build() {
        val context = requireContext()
        val plain = PlainView(context); val surface = VideoSurface(context); val texture = VideoTexture(context)
        title("普通 View（主线程画）"); add(plain, 44)
        title("SurfaceView（子线程画）"); add(surface, 44)
        title("TextureView（子线程画）"); add(texture, 44)
        buttons("把主线程卡住 2 秒" to {
            // 等按钮的动画做完
            main.postDelayed({
                val before = listOf(plain.frames, surface.frames, texture.frames)
                // ④ 故意把主线程卡住 2 秒
                Thread.sleep(2000)
                log("这 2 秒里画了：普通 View ${plain.frames - before[0]} 帧，SurfaceView ${surface.frames - before[1]} 帧，TextureView ${texture.frames - before[2]} 帧")
                log("屏幕上只有 SurfaceView 一直在动。TextureView 虽然画了，但要等主线程把它合到界面上，所以也停住了")
            }, 400)
        }, "转个角度、变透明" to {
            // ⑤ 三个一起转角度、变透明
            for (view in listOf(plain, surface, texture)) view.animate().rotation(if (view.rotation == 0f) 4f else 0f).alpha(if (view.alpha == 1f) 0.4f else 1f).duration = 500
            log("TextureView 像普通 View 一样能转、能变透明；SurfaceView 是单独的一块画面，会变形或者跟不上")
        })
        text("SurfaceView 省电、性能好，看视频、相机、游戏用它；要跟着做动画，才用 TextureView。")
    }
}
