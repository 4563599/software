package com.demo.cases

import android.view.LayoutInflater
import android.view.View
import android.widget.Button
import android.widget.TextView
import com.demo.*

/**
 * A52 ButterKnife 的原理
 * 场景：不想写一堆 findViewById。
 * 一开始的做法是运行时反射；ButterKnife 改成编译时生成代码，效果一样，但没有反射的开销。
 */
class A52_ButterKnives : CasePage() {
    /** 写法和 ButterKnife 一样：标上注解就行 */
    class Card {
        @Bind("a52_name") lateinit var name: TextView
        @Bind("a52_button") lateinit var button: Button
    }

    override fun build() {
        val view = LayoutInflater.from(context).inflate(R.layout.a52_card, null)
        add(view)
        val card = Card()
        // ① 用反射：找到带注解的变量，一个个赋值
        buttons("绑定（反射）" to { ReflectKnife.bind(card, view); card.name.text = "反射绑定好了"; good("找到了带注解的变量，逐个赋值") },
            // ② 用生成的代码：就是普通的赋值
            "绑定（生成的代码）" to { Card_ViewBinding.bind(card, view); card.name.text = "生成的代码绑定好了"; good("就是普通的赋值") })

        title("各绑定 2000 次")
        val bars = bars()
        buttons("比一比" to {
            fun ms(work: () -> Unit): Double { repeat(300) { work() }; val start = System.nanoTime(); repeat(2000) { work() }; return (System.nanoTime() - start) / 1e6 }
            // ③ 各做 2000 次，比用时
            val a = ms { ReflectKnife.bind(card, view) }; val b = ms { Card_ViewBinding.bind(card, view) }
            bars.put("反射", a, "%.1f 毫秒".format(a), C.red); bars.put("编译时生成的代码", b, "%.1f 毫秒".format(b), C.green)
        })
        text("ButterKnife 用注解处理器（APT）：编译时找到注解，自动写出 Card_ViewBinding.java；运行时只反射一次，找到这个类，然后调它。\n\n它已经停止维护。现在直接用系统的 ViewBinding，或者 Compose。同样用“编译时生成代码”的还有 Room、Hilt、Glide 的 @GlideModule。")
    }
}

@Retention(AnnotationRetention.RUNTIME) @Target(AnnotationTarget.FIELD)
annotation class Bind(val id: String)

object ReflectKnife {
    fun bind(target: Any, view: View) {
        // 错：每次绑定都要反射一遍
        for (field in target.javaClass.declaredFields) {
            val mark = field.getAnnotation(Bind::class.java) ?: continue
            field.isAccessible = true
            field.set(target, view.findViewById(ids.getValue(mark.id)))
        }
    }
    private val ids = mapOf("a52_name" to R.id.a52_name, "a52_button" to R.id.a52_button)
}

/** 假装是注解处理器自动生成的：名字固定是 类名 + _ViewBinding */
@Suppress("ClassName")
object Card_ViewBinding {
    // 关键：没有反射，就是普通的 findViewById
    fun bind(target: A52_ButterKnives.Card, view: View) {
        target.name = view.findViewById(R.id.a52_name)
        target.button = view.findViewById(R.id.a52_button)
    }
}
