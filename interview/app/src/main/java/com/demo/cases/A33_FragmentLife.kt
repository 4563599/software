package com.demo.cases

import android.os.Bundle
import android.view.LayoutInflater
import android.view.ViewGroup
import android.widget.FrameLayout
import androidx.fragment.app.Fragment

import androidx.viewpager2.adapter.FragmentStateAdapter
import androidx.viewpager2.widget.ViewPager2
import com.demo.*

/**
 * A33 Fragment 生命周期、replace 与 hide、懒加载
 * 场景：首页有 4 个标签页，打开时只想加载第一页，别的等看到了再加载。
 */
class A33_FragmentLife : CasePage() {
    class Child : Fragment() {
        private val name get() = arguments?.getString("name") ?: ""
        private var loaded = false
        private fun say(text: String) = Events.send("fragment", "$name $text")
        override fun onAttach(context: android.content.Context) { super.onAttach(context); say("onAttach") }
        override fun onCreate(state: Bundle?) { super.onCreate(state); say("onCreate") }
        override fun onCreateView(inflater: LayoutInflater, box: ViewGroup?, state: Bundle?) = requireContext().box(name, C.balls[name.hashCode().mod(C.balls.size)]).apply { say("onCreateView"); layoutParams = ViewGroup.LayoutParams(MATCH, MATCH) }
        // 关键：真正看得见才会走到这里，懒加载写在这
        override fun onResume() {
            super.onResume()
            say("onResume" + if (!loaded) "  ← 第一次看见，现在才去请求数据" else "  ← 又看见了，不再请求")
            loaded = true
        }
        override fun onPause() { super.onPause(); say("onPause") }
        override fun onHiddenChanged(hidden: Boolean) { say(if (hidden) "被 hide：只调 onHiddenChanged(true)，生命周期不动" else "被 show：onHiddenChanged(false)") }
        override fun onDestroyView() { super.onDestroyView(); say("onDestroyView") }
        override fun onDestroy() { super.onDestroy(); say("onDestroy") }
    }

    private fun child(name: String) = Child().apply { arguments = Bundle().apply { putString("name", name) } }

    override fun build() {
        onClose(Events.listen("fragment") { log(it) })
        val box = FrameLayout(requireContext()).apply { id = 1101 }
        add(box, 60)
        val manager = childFragmentManager
        title("replace：旧的整个销毁；hide：只是藏起来")
        // ① replace：旧的整个销毁
        buttons("replace 甲" to { log("→ replace 甲"); manager.beginTransaction().replace(1101, child("甲")).commit() },
            "replace 乙" to { log("→ replace 乙"); manager.beginTransaction().replace(1101, child("乙")).commit() },
            // ② 放进返回栈：只销毁界面，对象还在
            "replace 丙，放进返回栈" to { log("→ replace 丙 + addToBackStack：旧的只销毁界面，对象还在"); manager.beginTransaction().replace(1101, child("丙")).addToBackStack(null).commit() },
            "返回" to { log("→ popBackStack"); manager.popBackStack() },
            // ③ hide / show：只是藏起来，生命周期不走
            "hide / show" to { val now = manager.findFragmentById(1101); if (now == null) bad("先 replace 一个") else { val move = manager.beginTransaction(); (if (now.isHidden) move.show(now) else move.hide(now)).commit() } })

        title("懒加载：左右滑动看日志")
        val pager = ViewPager2(requireContext()).apply {
            id = 1102
            // 旁边的一页会提前创建好
            // ④ 旁边的一页会提前创建，但不会走 onResume
            offscreenPageLimit = 1
            adapter = object : FragmentStateAdapter(manager, viewLifecycleOwner.lifecycle) { override fun getItemCount() = 4; override fun createFragment(position: Int) = child("第${position + 1}页") }
        }
        add(pager, 90)
        text("旁边的页面已经创建了，但停在 onStart，不会 onResume，所以没有请求数据。旧的 ViewPager 要用 setMaxLifecycle 或者 BEHAVIOR_RESUME_ONLY_CURRENT_FRAGMENT 才有这个效果。")
    }

}
