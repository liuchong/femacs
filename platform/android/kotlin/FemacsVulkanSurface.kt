package org.femacs

import android.content.Context
import android.hardware.display.DisplayManager
import android.text.Editable
import android.text.InputType
import android.view.Choreographer
import android.view.Display
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.Surface
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection

class FemacsVulkanSurface(context: Context) : SurfaceView(context), SurfaceHolder.Callback, Choreographer.FrameCallback {
    private var frameSeq: Long = 1L
    private var running: Boolean = false

    companion object {
        @JvmStatic external fun nativeSurfaceCreated(surface: Surface, width: Int, height: Int, refreshHz: Int)
        @JvmStatic external fun nativeSurfaceChanged(width: Int, height: Int, refreshHz: Int)
        @JvmStatic external fun nativeSurfaceDestroyed()
        @JvmStatic external fun nativeOnChoreographerFrame(frameId: Long, frameTimeNanos: Long): Long
        @JvmStatic external fun nativePushInputEvent(kind: Int, keycode: Int, modifiers: Int, deltaX: Float, deltaY: Float, text: String?)
        @JvmStatic external fun nativeQueryImeAnchor(frameId: Long, outRect: IntArray): Int
    }

    init {
        isFocusable = true
        isFocusableInTouchMode = true
        holder.addCallback(this)
    }

    private fun displayRefreshHz(): Int {
        val dm = context.getSystemService(Context.DISPLAY_SERVICE) as? DisplayManager
        val rate = dm?.getDisplay(Display.DEFAULT_DISPLAY)?.refreshRate ?: 60f
        return rate.toInt().coerceAtLeast(60)
    }

    override fun surfaceCreated(holder: SurfaceHolder) {
        val frame = holder.surfaceFrame
        val w = frame.width().coerceAtLeast(1)
        val h = frame.height().coerceAtLeast(1)
        nativeSurfaceCreated(holder.surface, w, h, displayRefreshHz())
        running = true
        Choreographer.getInstance().postFrameCallback(this)
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        nativeSurfaceChanged(width.coerceAtLeast(1), height.coerceAtLeast(1), displayRefreshHz())
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        running = false
        Choreographer.getInstance().removeFrameCallback(this)
        nativeSurfaceDestroyed()
    }

    override fun doFrame(frameTimeNanos: Long) {
        if (!running) return
        frameSeq += 1L
        nativeOnChoreographerFrame(frameSeq, frameTimeNanos)
        Choreographer.getInstance().postFrameCallback(this)
    }

    override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection {
        outAttrs.inputType = InputType.TYPE_CLASS_TEXT or
            InputType.TYPE_TEXT_FLAG_MULTI_LINE or
            InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
        outAttrs.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI or EditorInfo.IME_FLAG_NO_FULLSCREEN
        return object : BaseInputConnection(this, true) {
            override fun setComposingText(text: CharSequence?, newCursorPosition: Int): Boolean {
                nativePushInputEvent(3, 0, 0, 0f, 0f, text?.toString() ?: "")
                return super.setComposingText(text, newCursorPosition)
            }

            override fun commitText(text: CharSequence?, newCursorPosition: Int): Boolean {
                nativePushInputEvent(4, 0, 0, 0f, 0f, text?.toString() ?: "")
                val editable: Editable? = editable
                editable?.clear()
                return true
            }
        }
    }

    override fun onCheckIsTextEditor(): Boolean = true

    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        nativePushInputEvent(1, keyCode, event.metaState, 0f, 0f, null)
        return true
    }

    override fun onKeyUp(keyCode: Int, event: KeyEvent): Boolean {
        nativePushInputEvent(2, keyCode, event.metaState, 0f, 0f, null)
        return true
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_MOVE, MotionEvent.ACTION_UP -> {
                nativePushInputEvent(5, event.actionMasked, event.metaState, event.x, event.y, null)
            }
        }
        return true
    }
}
