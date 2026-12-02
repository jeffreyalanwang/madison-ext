import { useEffect, useRef, type RefObject } from "react";

/**
 * Cancels a callback if it is called again before it finishes.
 * @param callback A callback that is canceled by the provided `AbortSignal`.
 * @returns
 */
export function deduplicatingCallback<T>(callback: (signal: AbortSignal) => T): () => T {
    let controller: AbortController | undefined = undefined;
    return () => {
        controller?.abort();
        controller = new AbortController();
        return callback(controller.signal);
    };
}

/**
 * Debounces a callback if it is called a second time, tripping the previous
 * call's abort signal. This is a superset of what `deduplicatingCallback` does.
 * 
 * Debounce occurs via `AbortSignal`.
 * Note that this means, on cancel, the callback might throw DOMException('AbortError').
 */
export function debouncedCallback<T>(callback: (signal: AbortSignal) => T): { (): Promise<T>, cancel(): void } {
    let controller: AbortController | undefined = undefined;
    const f = async () => {
        controller?.abort()
        controller = new AbortController()
        const signal = controller.signal // bind this invocation's AbortSignal before first await

        await new Promise(r => setTimeout(r, 500))
        signal.throwIfAborted()

        return callback(signal)
    }
    f.cancel = () => controller?.abort()
    return f
}

// Helpers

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