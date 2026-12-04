import { useEffect, useRef, type RefObject } from "react"

const ABORT_SYMBOL = Symbol('Abort originating from behavior.tsx')

/**
 * Cancels a callback if it is called again before it finishes.
 * 
 * Debounce occurs via `AbortSignal`.
 * Note that this means, on cancel, the callback might throw DOMException('AbortError').
 * 
 * If the function manages to finish (including if it ignores
 * the provided `AbortSignal`), its value is returned.
 *
 * @param callback A callback that is canceled by the provided `AbortSignal`.
 * @returns
 */
export function deduplicatingCallback(callback: (signal: AbortSignal) => void | Promise<void>): () => void {
    let controller: AbortController | undefined = undefined
    return async () => {
        controller?.abort(ABORT_SYMBOL)
        controller = new AbortController()
        try {
            await callback(controller.signal)
        } catch (e) {
            if (e === ABORT_SYMBOL) return
            else throw e
        }
    }
}

/**
 * Debounces a callback if it is called a second time, tripping the previous
 * call's abort signal. This is a superset of what `deduplicatingCallback` does.
 * 
 * Debounce occurs via `AbortSignal`.
 * Note that this means, on cancel, the callback might throw DOMException('AbortError').
 * 
 * If debounced/canceled, the function will not return, even if the inner
 * callback did return.
 */
export function debouncedCallback(callback: (signal: AbortSignal) => void | Promise<void>): { (): Promise<void>, cancel(): void } {
    let controller: AbortController | undefined = undefined
    const f = async () => {
        controller?.abort(ABORT_SYMBOL)
        controller = new AbortController()

        const signal = controller.signal // bind this invocation's AbortSignal before first await
        await new Promise(r => setTimeout(r, 500))
        try {
            callback(signal)
        } catch (e) {
            if (e === ABORT_SYMBOL) return
            else throw e
        }
    }
    f.cancel = () => controller?.abort(ABORT_SYMBOL)
    return f
}

// React helpers

/**
 * Functionally an immutable equivalent of useState.
 * @param factory Runs exactly once.
 */
export function useSingleBy<T>(factory: () => T): T {
    const ref = useRef<T | undefined>(undefined)

    // oxlint-disable-next-line react/refs
    if (!ref.current) {
        ref.current = factory()
    }

    // oxlint-disable-next-line react/refs
    return ref.current
}

/**
 * Allows a callback that must not change
 * to access the latest value of e.g. a React state.
 * @param value 
 * @returns 
 */
export function useUpdatedRef<T>(value: T): RefObject<T> {
    const ref = useRef(value)
    useEffect(() => {
        ref.current = value
    }, [value])
    return ref
}