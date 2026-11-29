import React, { useEffect, useState } from 'react';
import { resolveUploadUrl } from '../lib/storeSettings';
import { getServerBaseUrl } from '../lib/axios';

// Bounded LRU memory cache for resolved same-origin/backend image blobs (prevents memory leaks on long sessions)
const MAX_BLOB_CACHE_SIZE = 150;
const blobCache = new Map<string, string>();
const inFlightRequests = new Map<string, Promise<string>>();

const setBlobCache = (key: string, objectUrl: string) => {
    if (blobCache.has(key)) {
        blobCache.delete(key);
    }
    blobCache.set(key, objectUrl);
    while (blobCache.size > MAX_BLOB_CACHE_SIZE) {
        const oldest = blobCache.entries().next().value as [string, string] | undefined;
        if (!oldest) break;
        blobCache.delete(oldest[0]);
        if (oldest[1].startsWith('blob:')) {
            try {
                URL.revokeObjectURL(oldest[1]);
            } catch {
                // Ignore revoke errors
            }
        }
    }
};

const getBlobCache = (key: string): string | undefined => {
    const val = blobCache.get(key);
    if (val !== undefined) {
        // Refresh recency for LRU
        blobCache.delete(key);
        blobCache.set(key, val);
    }
    return val;
};

/**
 * Returns true ONLY when the URL points to our own backend origin (relative path or matching server base URL).
 * Third-party image hosts MUST NOT receive custom headers or auth credentials.
 */
const isTrustedBackendOrigin = (url: string): boolean => {
    if (url.startsWith('/')) return true;
    try {
        const targetOrigin = new URL(url).origin;
        const allowedOrigins = new Set<string>();
        if (typeof window !== 'undefined' && window.location?.origin) {
            allowedOrigins.add(window.location.origin);
        }
        const serverBase = getServerBaseUrl();
        if (serverBase) {
            try {
                allowedOrigins.add(new URL(serverBase).origin);
            } catch {
                // Ignore relative base URL
            }
        }
        return allowedOrigins.has(targetOrigin);
    } catch {
        return false;
    }
};

/**
 * Fetches a same-backend image URL with 'ngrok-skip-browser-warning' header (NEVER sending JWT Authorization)
 * so Android WebViews bypass ngrok interstitial pages. External third-party URLs are returned directly.
 */
export const fetchImageAsBlobUrl = async (rawUrl: string): Promise<string> => {
    const fullUrl = resolveUploadUrl(rawUrl);
    if (!fullUrl) return '';

    // If it's already a blob: or data: URL, return as-is
    if (fullUrl.startsWith('data:') || fullUrl.startsWith('blob:')) {
        return fullUrl;
    }

    // Never proxy/attach custom headers to third-party image hosts
    if (!isTrustedBackendOrigin(fullUrl)) {
        return fullUrl;
    }

    // Check existing in-memory LRU cache
    const cached = getBlobCache(fullUrl);
    if (cached) {
        return cached;
    }

    // De-duplicate concurrent requests for the exact same image
    if (inFlightRequests.has(fullUrl)) {
        return inFlightRequests.get(fullUrl)!;
    }

    const fetchPromise = (async () => {
        try {
            const response = await fetch(fullUrl, {
                method: 'GET',
                headers: {
                    'ngrok-skip-browser-warning': 'true',
                },
            });

            if (!response.ok) {
                throw new Error(`HTTP ${response.status} when fetching image: ${fullUrl}`);
            }

            const blob = await response.blob();
            // Validate that we received an actual image and not an HTML error/interstitial page
            if (blob.type.includes('text/html')) {
                throw new Error(`Expected image, received HTML text for: ${fullUrl}`);
            }

            const objectUrl = URL.createObjectURL(blob);
            setBlobCache(fullUrl, objectUrl);
            return objectUrl;
        } catch (err) {
            console.warn('[SafeImage] Failed to convert image to blob, falling back to direct URL:', err);
            return fullUrl;
        } finally {
            inFlightRequests.delete(fullUrl);
        }
    })();

    inFlightRequests.set(fullUrl, fetchPromise);
    return fetchPromise;
};

/**
 * Custom React hook that resolves any upload/image URL to a safe blob URL for Android WebView.
 */
export const useSafeImageSrc = (rawUrl?: string | null): string | null => {
    const [src, setSrc] = useState<string | null>(() => {
        if (!rawUrl) return null;
        const full = resolveUploadUrl(rawUrl);
        if (!full) return null;
        if (full.startsWith('data:') || full.startsWith('blob:') || !isTrustedBackendOrigin(full)) {
            return full;
        }
        return getBlobCache(full) || null;
    });

    useEffect(() => {
        if (!rawUrl || !rawUrl.trim()) {
            setSrc(null);
            return;
        }

        const fullUrl = resolveUploadUrl(rawUrl);
        if (!fullUrl) {
            setSrc(null);
            return;
        }

        if (fullUrl.startsWith('data:') || fullUrl.startsWith('blob:') || !isTrustedBackendOrigin(fullUrl)) {
            setSrc(fullUrl);
            return;
        }

        const cached = getBlobCache(fullUrl);
        if (cached) {
            setSrc(cached);
            return;
        }

        let isMounted = true;
        fetchImageAsBlobUrl(fullUrl).then((resolved) => {
            if (isMounted) {
                setSrc(resolved);
            }
        });

        return () => {
            isMounted = false;
        };
    }, [rawUrl]);

    return src;
};

export interface SafeImageProps extends Omit<React.ImgHTMLAttributes<HTMLImageElement>, 'src'> {
    src?: string | null;
    fallback?: React.ReactNode;
}

/**
 * Safe drop-in replacement for <img> tags that guarantees same-backend images bypass
 * ngrok browser warning interstitials while keeping third-party image loads credential-free.
 */
export const SafeImage: React.FC<SafeImageProps> = ({
    src: rawSrc,
    alt,
    className,
    style,
    fallback,
    onError,
    referrerPolicy = 'no-referrer',
    ...props
}) => {
    const safeSrc = useSafeImageSrc(rawSrc);
    const [hasError, setHasError] = useState(false);

    useEffect(() => {
        setHasError(false);
    }, [rawSrc]);

    if (!rawSrc || hasError) {
        if (fallback) return <>{fallback}</>;
        return null;
    }

    if (!safeSrc) {
        return (
            <div
                className={`animate-pulse bg-zinc-100 ${className || ''}`}
                style={style}
                aria-label={alt || 'Memuat gambar...'}
            />
        );
    }

    return (
        <img
            src={safeSrc}
            alt={alt}
            className={className}
            style={style}
            referrerPolicy={referrerPolicy}
            onError={(e) => {
                setHasError(true);
                onError?.(e);
            }}
            {...props}
        />
    );
};

export default SafeImage;
